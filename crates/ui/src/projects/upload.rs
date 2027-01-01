//! Upload with review at the Publish stage (#77). For a network Bardo
//! uploads to, the inspector offers "Review upload": a card with the file,
//! the connected channel, the title, description and tags as the network
//! gets them, the visibility, made for kids and the synthetic-content
//! disclosure. Nothing is sent until the user confirms the card; a change
//! after they opened it sends them back to a new review. The upload then
//! runs as a job the stage follows: stop, resume and retry, with the state
//! the post section shows.
//!
//! The review can also schedule the video (#78): the date and time are typed
//! in the interface language's order and the system's time zone, which the
//! card names. A scheduled upload offers "Change time" and "Cancel schedule"
//! until the network publishes it.
//!
//! A Reel (#81) is reviewed with its caption, the cover time (seconds or
//! m:ss), "Also show in Feed" and the AI label. A rendered file that falls
//! short of the Reel specs blocks the review, and the section lists why.
//!
//! Instagram takes no publish time, so a Reel scheduled in the review (#82)
//! is published by Bardo at its due time; the card says Bardo must be open
//! then and the computer on. A Reel whose due time passed without it offers
//! "Post now", "New time" and "Cancel post", as the missed-posts list does
//! when Bardo opens ([`crate::missed`]).
//!
//! A TikTok upload (#84) goes to the creator's inbox as a draft: the review
//! shows the file, the account and the caption to paste, says the post is
//! finished in the TikTok app, and has no visibility, time or made for kids.
//! A file outside TikTok's specs blocks it, and so does TikTok's cap of
//! drafts from apps in 24 hours, with when the next one may go.
//!
//! An X post (#147) is reviewed with its text, when it goes (at once once
//! processed, or scheduled in Bardo as a Reel is) and X's "Made with AI"
//! label. X bills each post, so the review shows what it costs, and asks
//! before a post that reaches X's monthly budget.

use std::time::SystemTime;

use bardo_app::bardo_domain::{
    JobId, Placement, PublicationId, ScheduleProblem, UploadFailure, Visibility, format_cover_time,
    parse_cover_time,
};
use bardo_app::{
    AdUploadChoices, Bardo, BudgetConsent, ByHand, Control, MissedPostError, NoFile, PostStep,
    ScheduleError, ScheduleResult, Text, TourAnchor, UploadBlock, UploadChoices, UploadReview,
    UploadReviewError, UploadState,
};
use gpui_kit::component::input::InputEvent;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, MouseButton, ObjectFit, SharedString, Window, div, img,
};

use super::{ProjectsScreen, clock, muted};
use crate::appearance::look;
use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;
use crate::spend::{budget_question, review_cost, usual_price};

fn label(text: SharedString) -> gpui_kit::Div {
    div().text_caption().font_semibold().child(text)
}

/// The connected channel and the account's handle, once when they are the
/// same name (an Instagram account is its username).
fn account_line(channel: &str, handle: &str) -> String {
    let handle = format!("@{}", handle.trim_start_matches('@'));
    if channel.eq_ignore_ascii_case(&handle) {
        handle
    } else {
        format!("{channel} · {handle}")
    }
}

/// Where the credits of a post go (#442); nothing when it has none.
pub(crate) fn credits_line(bardo: &Bardo, review: &UploadReview) -> Option<SharedString> {
    Some(match review.placement {
        Placement::Text => tr(bardo, Text::CreditsInText),
        Placement::Card => {
            let seconds = review
                .render
                .as_ref()
                .map(|render| render.credits.card_length.as_secs())
                .unwrap_or_default()
                .to_string();
            bardo
                .text_with(Text::CreditsOnCard, &[("seconds", &seconds)])
                .into()
        }
        Placement::OnScreen => tr(bardo, Text::CreditsOnScreen),
        Placement::Missing => tr(bardo, Text::CreditsMissing),
        Placement::None => return None,
    })
}

/// What keeps `review`'s upload, where that is its account.
fn account_block(review: &UploadReview) -> Option<UploadBlock> {
    (review.block()).filter(|block| {
        matches!(
            block,
            UploadBlock::NotConnected | UploadBlock::ReconnectNeeded
        )
    })
}

/// What the user is doing to a scheduled upload, or to one that missed
/// its due time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::projects) enum ScheduleEdit {
    /// Typing a new publish time.
    Change,
    /// Asked to cancel the schedule; the stage asks first.
    Cancel,
    /// Typing a new due time for a missed post.
    NewTime,
    /// Asked to cancel a missed post; the stage asks first.
    CancelPost,
}

impl ScheduleEdit {
    fn of_missed(self) -> bool {
        matches!(self, ScheduleEdit::NewTime | ScheduleEdit::CancelPost)
    }
}

/// What the user does with a post Bardo publishes at its time, missed for
/// the most part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MissedAction {
    SendNow,
    NewTime,
    /// Of a post that is not missed: it still waits for its time.
    ChangeTime,
    Cancel,
}

impl ProjectsScreen {
    /// Reads the shown network's upload review, when Bardo uploads to it.
    /// An open review of another network closes.
    pub(super) fn load_upload(&mut self, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let shown = self
            .export_view
            .as_ref()
            .and_then(|view| self.shown_network(view))
            .map(|target| target.network);
        self.upload_now = match (self.project, shown) {
            (Some(project), Some(network)) if bardo.uploads_to(network) => {
                bardo.upload_review(project, network).ok()
            }
            _ => None,
        };
        if self
            .upload_draft
            .as_ref()
            .is_some_and(|(review, _)| Some(review.network) != shown)
        {
            self.upload_draft = None;
        }
        // A change of time only stays open while the upload is scheduled,
        // or missed for a missed post's.
        let open = match self.schedule_edit {
            Some(edit) if edit.of_missed() => self.missed_upload(cx).is_some(),
            Some(ScheduleEdit::Change) => {
                self.scheduled_upload(cx).is_some() || self.due_upload(cx).is_some()
            }
            Some(_) => self.scheduled_upload(cx).is_some(),
            None => true,
        };
        if !open {
            self.schedule_edit = None;
        }
    }

    /// The shown network's upload when its due time passed without it: its
    /// publication and due time.
    fn missed_upload(&self, cx: &Context<Self>) -> Option<(PublicationId, SystemTime)> {
        let publication = self.upload_now.as_ref()?.replaces.as_ref()?;
        match self.bardo.read(cx).upload_state(publication)? {
            UploadState::Missed(at) => Some((publication.id, at)),
            _ => None,
        }
    }

    /// The shown network's upload when it is scheduled and its job is done:
    /// its publication and publish time.
    fn scheduled_upload(&self, cx: &Context<Self>) -> Option<(PublicationId, SystemTime)> {
        let publication = self.upload_now.as_ref()?.replaces.as_ref()?;
        match self.bardo.read(cx).upload_state(publication)? {
            UploadState::Scheduled(at) => Some((publication.id, at)),
            _ => None,
        }
    }

    /// The shown network's upload when it waits for Bardo to post it at its
    /// due time: its publication and that time.
    fn due_upload(&self, cx: &Context<Self>) -> Option<(PublicationId, SystemTime)> {
        let publication = self.upload_now.as_ref()?.replaces.as_ref()?;
        match self.bardo.read(cx).upload_state(publication)? {
            UploadState::Due(at) => Some((publication.id, at)),
            _ => None,
        }
    }

    /// The review shows what the user just saved of the post, with the
    /// choices made on it. One that held no longer before the save is left
    /// as it is: confirming it says what changed.
    pub(super) fn review_what_was_saved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let held = match (&self.upload_draft, &self.upload_now) {
            (Some((review, _)), Some(now)) => review == now,
            _ => false,
        };
        self.load(window, cx);
        if held && let (Some((review, _)), Some(now)) = (&mut self.upload_draft, &self.upload_now) {
            *review = now.clone();
        }
    }

    pub(super) fn open_upload_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(review) = self.upload_now.clone() {
            let choices = review.choices();
            self.upload_draft = Some((review, choices));
            self.upload_error = None;
            self.upload_budget_ask = None;
            self.upload_scheduled = false;
            self.schedule_edit = None;
            self.schedule_notice = None;
            self.cover_problem = None;
            self.ad_disclosure = None;
            self.sponsor_problem = None;
            self.ad_sponsors
                .update(cx, |input, cx| input.set_value("", window, cx));
            let cover = self
                .bardo
                .read(cx)
                .localized_decimal(&format_cover_time(choices.cover));
            self.upload_cover
                .update(cx, |input, cx| input.set_value(cover, window, cx));
            let at = self.bardo.read(cx).default_publish_time();
            self.fill_schedule(at, window, cx);
            // The button pressed is gone: Tab goes on in the review.
            window.focus(&self.post_focus, cx);
        }
        cx.notify();
    }

    /// Places `at` in the date and time fields.
    fn fill_schedule(&mut self, at: SystemTime, window: &mut Window, cx: &mut Context<Self>) {
        let (date, time) = self.bardo.read(cx).publish_time_fields(at);
        self.schedule_date
            .update(cx, |input, cx| input.set_value(date, window, cx));
        self.schedule_time
            .update(cx, |input, cx| input.set_value(time, window, cx));
        self.schedule_problem = None;
    }

    /// Typing a publish time retires the problem shown for the last one.
    pub(super) fn schedule_typed(&mut self, event: &InputEvent, cx: &mut Context<Self>) {
        if matches!(event, InputEvent::Change) && self.schedule_problem.is_some() {
            self.schedule_problem = None;
            cx.notify();
        }
    }

    /// The publish time the fields hold.
    fn typed_publish_time(&self, cx: &Context<Self>) -> Result<SystemTime, ScheduleProblem> {
        let date = self.schedule_date.read(cx).value();
        let time = self.schedule_time.read(cx).value();
        self.bardo.read(cx).publish_time(&date, &time)
    }

    fn open_schedule_edit(
        &mut self,
        edit: ScheduleEdit,
        at: SystemTime,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(edit, ScheduleEdit::Change | ScheduleEdit::NewTime) {
            self.fill_schedule(at, window, cx);
        }
        self.schedule_edit = Some(edit);
        self.schedule_notice = None;
        self.upload_error = None;
        // The button pressed is gone: the keyboard goes on in what it
        // opened, at the date where there is one to type.
        if matches!(edit, ScheduleEdit::Change | ScheduleEdit::NewTime) {
            self.schedule_date
                .update(cx, |date, cx| date.focus(window, cx));
        } else {
            window.focus(&self.post_focus, cx);
        }
        cx.notify();
    }

    /// Sends the new publish time, or the cancellation (`cancel`), to the
    /// network on a background thread; the stage shows how it ended.
    fn send_schedule_change(
        &mut self,
        publication: PublicationId,
        cancel: bool,
        cx: &mut Context<Self>,
    ) {
        let publish_at = if cancel {
            None
        } else {
            match self.typed_publish_time(cx) {
                Ok(at) => Some(at),
                Err(problem) => {
                    self.schedule_problem = Some(Text::ScheduleProblem(problem));
                    cx.notify();
                    return;
                }
            }
        };
        let update = match self.bardo.read(cx).schedule_change(publication, publish_at) {
            Ok(update) => update,
            Err(ScheduleError::Problem(problem)) => {
                self.schedule_problem = Some(Text::ScheduleProblem(problem));
                cx.notify();
                return;
            }
            Err(error) => {
                self.schedule_edit = None;
                self.schedule_notice = Some((Tone::Danger, error.message()));
                cx.notify();
                return;
            }
        };
        let bardo = self.bardo.clone();
        self.schedule_task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { update.run() })
                .await;
            bardo.update(cx, |_, cx| cx.notify());
            let _ = this.update_in(cx, |this, window, cx| {
                this.schedule_task = None;
                this.schedule_notice = Some(match result {
                    Ok(ScheduleResult::Rescheduled(_)) => {
                        this.schedule_edit = None;
                        (Tone::Success, Text::ScheduleChanged)
                    }
                    Ok(ScheduleResult::Cancelled) => {
                        this.schedule_edit = None;
                        (Tone::Success, Text::ScheduleCancelled)
                    }
                    Ok(ScheduleResult::AlreadyLive) => {
                        this.schedule_edit = None;
                        (Tone::Warning, Text::ScheduleAlreadyLive)
                    }
                    Err(ScheduleError::Problem(problem)) => {
                        this.schedule_problem = Some(Text::ScheduleProblem(problem));
                        (Tone::Danger, Text::ScheduleProblem(problem))
                    }
                    Err(error) => (Tone::Danger, error.message()),
                });
                if this.schedule_problem.is_some() {
                    this.schedule_notice = None;
                }
                this.load(window, cx);
                cx.notify();
            });
        }));
        self.schedule_notice = None;
        cx.notify();
    }

    /// Sends a missed post now, gives it the typed time or cancels it.
    fn missed_action(
        &mut self,
        publication: PublicationId,
        action: MissedAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = match action {
            MissedAction::SendNow => self.bardo.read(cx).send_missed_now(publication),
            MissedAction::NewTime => match self.typed_publish_time(cx) {
                Ok(at) => self.bardo.read(cx).reschedule_missed(publication, at),
                Err(problem) => Err(MissedPostError::Schedule(problem)),
            },
            MissedAction::ChangeTime => match self.typed_publish_time(cx) {
                Ok(at) => self.bardo.read(cx).change_due(publication, at),
                Err(problem) => Err(MissedPostError::Schedule(problem)),
            },
            MissedAction::Cancel => self.bardo.read(cx).cancel_missed(publication),
        };
        match result {
            Ok(()) => {
                self.schedule_edit = None;
                self.schedule_notice = Some((
                    Tone::Success,
                    match action {
                        MissedAction::SendNow => Text::MissedSent,
                        MissedAction::NewTime | MissedAction::ChangeTime => Text::MissedRescheduled,
                        MissedAction::Cancel => Text::MissedCancelled,
                    },
                ));
            }
            Err(MissedPostError::Schedule(problem)) => {
                self.schedule_problem = Some(Text::ScheduleProblem(problem));
            }
            Err(error) => {
                self.schedule_edit = None;
                self.schedule_notice = Some((Tone::Danger, error.message()));
            }
        }
        self.load(window, cx);
        cx.notify();
    }

    fn change_upload(&mut self, change: impl FnOnce(&mut UploadChoices), cx: &mut Context<Self>) {
        if let Some((_, choices)) = self.upload_draft.as_mut() {
            change(choices);
        }
        cx.notify();
    }

    /// Starts the upload the user reviewed. A review that no longer holds
    /// closes, so the next one shows what changed.
    pub(super) fn confirm_upload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The budget's question asks to go on too, over edits made since.
        if self.shown_post_unsaved(cx) {
            cx.notify();
            return;
        }
        let Some((review, mut choices)) = self.upload_draft.clone() else {
            return;
        };
        if review.is_reel() {
            let typed = self.upload_cover.read(cx).value();
            match parse_cover_time(&typed) {
                Some(cover) => choices.cover = cover,
                None => {
                    self.cover_problem = Some(Text::UploadCoverInvalid);
                    kit::show_answer();
                    cx.notify();
                    return;
                }
            }
        }
        if self.upload_scheduled {
            match self.typed_publish_time(cx) {
                Ok(at) => choices.publish_at = Some(at),
                Err(problem) => {
                    self.schedule_problem = Some(Text::ScheduleProblem(problem));
                    kit::show_answer();
                    cx.notify();
                    return;
                }
            }
        }
        self.upload_budget_ask = None;
        self.sponsor_problem = None;
        let started = match &review.ad {
            // An ad goes with its disclosure and the items acknowledged.
            Some(_) => {
                let ad_choices = AdUploadChoices {
                    disclosure: self.ad_disclosure,
                    sponsors: self.ad_sponsors.read(cx).value().to_string(),
                    acknowledged: self.ad_acknowledged.clone(),
                };
                self.bardo
                    .read(cx)
                    .start_ad_upload(&review, choices, &ad_choices)
            }
            None => self.bardo.read(cx).start_upload(&review, choices),
        };
        match started {
            Ok(_) => {
                self.upload_draft = None;
                self.upload_error = None;
                self.export_notice = Some(Text::UploadQueued);
                // The button pressed is gone: Tab goes on where the post
                // says how it goes, in view.
                window.focus(&self.post_focus, cx);
                self.led_to.post.set(true);
            }
            Err(UploadReviewError::OverBudget(estimate)) => {
                self.upload_budget_ask = Some(estimate);
            }
            Err(UploadReviewError::Schedule(problem)) => {
                self.schedule_problem = Some(Text::ScheduleProblem(problem));
                kit::show_answer();
            }
            Err(UploadReviewError::CoverPastEnd) => {
                self.cover_problem = Some(Text::UploadCoverPastEnd);
                kit::show_answer();
            }
            Err(UploadReviewError::Sponsors(problem)) => {
                self.sponsor_problem = Some(Text::SponsorError(problem));
                kit::show_answer();
            }
            Err(error) => {
                if matches!(
                    error,
                    UploadReviewError::Changed | UploadReviewError::Blocked(_)
                ) {
                    self.upload_draft = None;
                }
                self.upload_error = Some(error.message());
                self.led_to.refusal.set(true);
            }
        }
        self.load(window, cx);
        cx.notify();
    }

    fn upload_job_action(
        &mut self,
        job: JobId,
        resume: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bardo = self.bardo.read(cx);
        self.upload_error = if resume {
            bardo.resume_upload(job).err().map(|error| error.message())
        } else {
            bardo.cancel_job(job).err().map(|_| Text::UploadNotStarted)
        };
        self.load(window, cx);
        cx.notify();
    }

    fn check_upload_again(
        &mut self,
        publication: PublicationId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bardo = self.bardo.read(cx);
        self.upload_error = bardo
            .check_upload(publication)
            .err()
            .map(|error| error.message());
        self.load(window, cx);
        cx.notify();
    }

    /// What an upload to the shown network does, as a mark beside the post's
    /// heading; `None` for a network Bardo does not upload to.
    pub(super) fn upload_mark(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let now = self.upload_now.as_ref()?;
        let bardo = self.bardo.read(cx);
        Some(
            guide::info(
                bardo,
                "upload-info",
                tr(
                    bardo,
                    if now.is_reel() {
                        Text::UploadReelHint
                    } else if now.is_draft() {
                        Text::UploadDraftHint
                    } else if now.is_post() {
                        Text::UploadPostHint
                    } else {
                        Text::UploadHint
                    },
                ),
                guide::refs::UPLOADING_REVIEW,
            )
            .into_any_element(),
        )
    }

    /// The open review of the shown network's upload.
    pub(super) fn open_upload_card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.upload_now.as_ref()?;
        let (review, choices) = self.upload_draft.as_ref()?;
        Some(
            v_flex()
                .gap_2()
                .child(self.upload_card(review, *choices, cx))
                .children(self.upload_refused(cx))
                .into_any_element(),
        )
    }

    /// What the shown network's upload offers now, what leads first: what
    /// its state asks for, and the review of an upload where one may go.
    /// Nothing `leads` while the account comes first.
    pub(super) fn upload_actions(
        &self,
        step: PostStep,
        leads: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(now) = self.upload_now.as_ref() else {
            return Vec::new();
        };
        let bardo = self.bardo.read(cx);
        // The current upload's job: stop it, or resume or retry it.
        let upload = now.replaces.as_ref().and_then(|publication| {
            Some((publication.upload()?.job, bardo.upload_state(publication)?))
        });
        let shown = now.replaces.as_ref().map(|publication| publication.id);
        let active = upload.as_ref().is_some_and(|(_, state)| state.is_active());
        let idle = self.schedule_edit.is_none() && self.schedule_task.is_none();
        let mut actions = Vec::new();
        // One Bardo posts at its time: another time, before *Stop*.
        if let Some((_, at)) = self.due_upload(cx).filter(|_| idle) {
            actions.push(self.change_time_button(at, leads, cx));
        }
        match upload {
            // Another time is being typed where *Stop* was: a second click on
            // *Change time* never lands on it.
            Some(_) if active && !idle => {}
            Some((job, _)) if active => {
                actions.push(
                    kit::button(
                        "upload-stop",
                        tr(bardo, Text::UploadStop),
                        kit::Rank::Secondary,
                    )
                    .debug_selector(|| "upload-stop".into())
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.upload_job_action(job, false, window, cx);
                        },
                    )),
                );
            }
            Some((job, UploadState::Stopped)) => {
                actions.push(
                    kit::button(
                        "upload-resume",
                        tr(bardo, Text::UploadResume),
                        kit::lead_if(leads, kit::Lead::NextStep),
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.upload_job_action(job, true, window, cx);
                        },
                    )),
                );
            }
            Some((
                job,
                UploadState::Failed {
                    retryable: true, ..
                },
            )) => {
                actions.push(
                    kit::button(
                        "upload-retry",
                        tr(bardo, Text::UploadRetry),
                        kit::lead_if(leads, kit::Lead::NextStep),
                    )
                    .debug_selector(|| "upload-retry".into())
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.upload_job_action(job, true, window, cx);
                        },
                    )),
                );
            }
            Some((_, UploadState::StillProcessing)) => {
                actions.push(
                    kit::button(
                        "upload-check",
                        tr(bardo, Text::UploadCheckAgain),
                        kit::lead_if(leads, kit::Lead::NextStep),
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            if let Some(publication) = shown {
                                this.check_upload_again(publication, window, cx);
                            }
                        },
                    )),
                );
            }
            _ => {}
        }
        // A scheduled upload: change its time or cancel the schedule.
        let scheduled = self.scheduled_upload(cx).filter(|_| !active);
        let away = self.scheduled_away(cx).is_some();
        if let Some((_, at)) = scheduled.filter(|_| idle && !away) {
            actions.push(self.change_time_button(at, leads, cx));
            actions.push(
                kit::button(
                    "schedule-cancel",
                    tr(bardo, Text::ScheduleCancel),
                    kit::Rank::Secondary,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.open_schedule_edit(ScheduleEdit::Cancel, at, window, cx);
                })),
            );
        }
        // A missed post: send it now, give it a new time or cancel it.
        let missed = self.missed_upload(cx);
        if let Some((publication, _)) = missed.filter(|_| idle) {
            let next = bardo.default_publish_time();
            actions.push(
                kit::button(
                    "missed-send",
                    tr(bardo, Text::MissedSendNow),
                    kit::lead_if(leads, kit::Lead::Decision),
                )
                .debug_selector(|| "missed-send".into())
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.missed_action(publication, MissedAction::SendNow, window, cx);
                })),
            );
            actions.push(
                kit::button(
                    "missed-new-time",
                    tr(bardo, Text::MissedNewTime),
                    kit::Rank::Secondary,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.open_schedule_edit(ScheduleEdit::NewTime, next, window, cx);
                })),
            );
            actions.push(
                kit::button(
                    "missed-cancel",
                    tr(bardo, Text::MissedCancel),
                    kit::Rank::Secondary,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.open_schedule_edit(ScheduleEdit::CancelPost, next, window, cx);
                })),
            );
        }
        // One already on its way or posted may be sent again, once reviewed.
        if !active && now.can_upload() {
            actions.push(
                kit::button(
                    "upload-review",
                    tr(
                        bardo,
                        if self.went_up() {
                            Text::UploadAgain
                        } else {
                            Text::UploadOpenReview
                        },
                    ),
                    kit::lead_if(step == PostStep::Review, kit::Lead::NextStep),
                )
                .debug_selector(|| "upload-review".into())
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.open_upload_review(window, cx);
                })),
            );
        }
        actions
            .into_iter()
            .map(IntoElement::into_any_element)
            .collect()
    }

    /// *Change time* of a post scheduled for `at`.
    fn change_time_button(&self, at: SystemTime, leads: bool, cx: &Context<Self>) -> kit::Button {
        kit::button(
            "schedule-change",
            tr(self.bardo.read(cx), Text::ScheduleChange),
            kit::lead_if(leads, kit::Lead::NextStep),
        )
        .debug_selector(|| "schedule-change".into())
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.open_schedule_edit(ScheduleEdit::Change, at, window, cx);
        }))
    }

    /// Whether the network already has a post of the video, uploaded or
    /// linked by hand: another upload is one more.
    fn went_up(&self) -> bool {
        let last = (self.upload_now.as_ref()).and_then(|now| now.replaces.as_ref());
        last.is_some_and(|last| (last.upload()).is_none_or(|upload| upload.status.is_on_network()))
    }

    /// What is wrong with the account of a post the network already has and
    /// makes public by itself: only changing that needs the account.
    pub(super) fn scheduled_away(&self, cx: &App) -> Option<UploadBlock> {
        let now = self.upload_now.as_ref()?;
        let state = self.bardo.read(cx).upload_state(now.replaces.as_ref()?)?;
        matches!(state, UploadState::Scheduled(_))
            .then(|| account_block(now))
            .flatten()
    }

    /// What keeps the shown network's upload, where that is its account and
    /// what is next for it needs one.
    pub(super) fn upload_wants_account(&self, cx: &App) -> Option<UploadBlock> {
        let now = self.upload_now.as_ref()?;
        let state = (now.replaces.as_ref())
            .and_then(|publication| self.bardo.read(cx).upload_state(publication));
        // A draft in the inbox is posted in the app, and the network makes
        // a scheduled video public by itself. One that Bardo posts at its
        // time would fail then.
        let goes_on = state.as_ref().is_some_and(|state| match state {
            UploadState::Due(_) => false,
            UploadState::DraftSent | UploadState::Scheduled(_) => true,
            state => state.is_active(),
        });
        account_block(now).filter(|_| !goes_on)
    }

    /// Whether the last refusal says what `step`'s line says too: it takes
    /// the line's place.
    fn refusal_is_the_line(&self, step: PostStep) -> bool {
        let Some(Text::UploadBlocked(refused)) = self.upload_error else {
            return false;
        };
        match step {
            PostStep::Render(NoFile::Gone) => refused == UploadBlock::FileGone,
            PostStep::Render(NoFile::Outdated) => refused == UploadBlock::RenderOutdated,
            PostStep::Render(NoFile::Never) => refused == UploadBlock::NoRender,
            PostStep::Export(ByHand::Held(block)) => refused == block,
            _ => false,
        }
    }

    /// That refusal, for the line's place.
    pub(super) fn refused_line(&self, step: PostStep, cx: &App) -> Option<AnyElement> {
        self.refusal_is_the_line(step)
            .then(|| self.upload_refused(cx))
            .flatten()
            .map(IntoElement::into_any_element)
    }

    /// What stands under those buttons: what keeps the upload, a change of
    /// its time, and how the last press went.
    pub(super) fn upload_said(&self, step: PostStep, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(now) = self.upload_now.as_ref() else {
            return Vec::new();
        };
        let bardo = self.bardo.read(cx);
        let scheduled = self.scheduled_upload(cx);
        let missed = self.missed_upload(cx);
        let due = self.due_upload(cx);
        let mut said: Vec<AnyElement> = self.studio_note(now, cx).into_iter().collect();
        // The line over them says it while the post is still to go, and the
        // upload's state where that is why it failed. *Connect the account*
        // leads beside it, so it takes no button of its own.
        let refused = (now.replaces.as_ref())
            .and_then(|publication| bardo.upload_state(publication))
            .is_some_and(|state| {
                matches!(
                    state,
                    UploadState::Failed {
                        failure: UploadFailure::ReconnectNeeded,
                        ..
                    }
                )
            });
        if step == PostStep::Upload
            && !refused
            && let Some(block) = self.upload_wants_account(cx)
        {
            let says = kit::words(Text::UploadBlocked(block), bardo);
            said.push(muted(cx, says).into_any_element());
        }
        if self.scheduled_away(cx).is_some() {
            let network = bardo.text(Text::NetworkName(now.network));
            let says = bardo.text_with(Text::PostScheduledAway, &[("network", &network)]);
            said.push(muted(cx, says.into()));
        }
        if step == PostStep::Export(ByHand::Held(UploadBlock::Specs)) {
            said.push(
                v_flex()
                    .gap_1()
                    .child(label(tr(
                        bardo,
                        if now.is_draft() {
                            Text::UploadTikTokSpecsTitle
                        } else {
                            Text::UploadSpecsTitle
                        },
                    )))
                    .children(
                        now.spec_problems
                            .iter()
                            .map(|problem| kit::notice(Tone::Danger, bardo.spec_text(problem), cx)),
                    )
                    .into_any_element(),
            );
        }
        // Also under a draft already sent, which loses *Upload again* to it.
        if let Some(free_at) =
            (now.drafts_free_at).filter(|_| now.block() == Some(UploadBlock::DraftLimit))
        {
            said.push(
                kit::notice(Tone::Warning, bardo.draft_limit_text(free_at), cx).into_any_element(),
            );
        }
        if let Some((publication, _)) = scheduled.or(missed).or(due) {
            said.extend(self.schedule_editor(publication, cx));
        }
        let network = bardo.text(Text::NetworkName(now.network)).into_owned();
        let with_network = |text: Text| bardo.text_with(text, &[("network", &network)]);
        if self.schedule_task.is_some() {
            said.push(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(Spinner::new().small())
                    .child(
                        div()
                            .text_body()
                            .child(SharedString::from(with_network(Text::ScheduleWorking))),
                    )
                    .into_any_element(),
            );
        }
        said.extend(
            self.schedule_notice
                .map(|(tone, text)| kit::notice(tone, with_network(text), cx).into_any_element()),
        );
        if !self.refusal_is_the_line(step) {
            said.extend(self.upload_refused(cx).map(IntoElement::into_any_element));
        }
        said
    }

    /// Why the last press did not upload: under the open review too, right
    /// below the button that was pressed.
    fn upload_refused(&self, cx: &gpui_kit::App) -> Option<gpui_kit::Div> {
        let bardo = self.bardo.read(cx);
        Some(
            div()
                .relative()
                .child(kit::said(Tone::Danger, self.upload_error?, bardo, cx))
                .child(kit::reveal_once(
                    self.led_to.refusal.clone(),
                    Some(&self.publish_scroll),
                )),
        )
    }

    /// The date and time fields with the zone they are read in, and why the
    /// typed time cannot be used.
    fn schedule_fields(&self, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let field = |name: Text, input: kit::LineInput| {
            v_flex().gap_1().child(label(tr(bardo, name))).child(
                div()
                    .w(kit::scaled(150.))
                    .child(input.called(tr(bardo, name))),
            )
        };
        let zone = bardo.typed_zone_text(
            &self.schedule_date.read(cx).value(),
            &self.schedule_time.read(cx).value(),
        );
        let zone = bardo.text_with(Text::ScheduleZone, &[("zone", &zone)]);
        v_flex()
            .gap(kit::scaled(6.))
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(field(Text::ScheduleDate, kit::input(&self.schedule_date)))
                    .child(field(Text::ScheduleTime, kit::input(&self.schedule_time))),
            )
            .child(muted(cx, SharedString::from(zone)))
            .children(
                self.schedule_problem
                    .map(|problem| kit::field_answer(problem, bardo, cx)),
            )
            .into_any_element()
    }

    /// The open change of a scheduled upload: the new time, or the question
    /// before cancelling. Nothing while the change is sent.
    fn schedule_editor(
        &self,
        publication: PublicationId,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let edit = self
            .schedule_edit
            .filter(|_| self.schedule_task.is_none())?;
        let bardo = self.bardo.read(cx);
        let network = self
            .upload_now
            .as_ref()
            .map(|now| bardo.text(Text::NetworkName(now.network)).into_owned())
            .unwrap_or_default();
        let back = |id: &'static str, text: Text| {
            kit::button(id, tr(bardo, text), kit::Rank::Quiet).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.schedule_edit = None;
                    this.schedule_problem = None;
                    cx.notify();
                },
            ))
        };
        let waits_here = self.due_upload(cx).is_some();
        let editor = match edit {
            ScheduleEdit::Change => v_flex().gap_2().child(self.schedule_fields(cx)).child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .child(back("schedule-back", Text::UploadBack))
                    .child(
                        kit::button(
                            "schedule-save",
                            tr(bardo, Text::ScheduleSave),
                            kit::Lead::Decision,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                if waits_here {
                                    let change = MissedAction::ChangeTime;
                                    this.missed_action(publication, change, window, cx);
                                } else {
                                    this.send_schedule_change(publication, false, cx);
                                }
                            },
                        )),
                    ),
            ),
            ScheduleEdit::Cancel => v_flex()
                .gap_2()
                .child(kit::notice(
                    Tone::Warning,
                    bardo.text_with(Text::ScheduleCancelConfirm, &[("network", &network)]),
                    cx,
                ))
                .child(
                    h_flex()
                        .gap_2()
                        .justify_end()
                        .child(back("schedule-keep", Text::ScheduleKeep))
                        .child(
                            kit::button(
                                "schedule-cancel-yes",
                                tr(bardo, Text::ScheduleCancelYes),
                                kit::Rank::Danger,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, _, cx| {
                                    this.send_schedule_change(publication, true, cx);
                                },
                            )),
                        ),
                ),
            ScheduleEdit::NewTime => v_flex().gap_2().child(self.schedule_fields(cx)).child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .child(back("missed-back", Text::UploadBack))
                    .child(
                        kit::button(
                            "missed-save",
                            tr(bardo, Text::MissedSave),
                            kit::Lead::Decision,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.missed_action(publication, MissedAction::NewTime, window, cx);
                            },
                        )),
                    ),
            ),
            ScheduleEdit::CancelPost => v_flex()
                .gap_2()
                .child(kit::notice(
                    Tone::Warning,
                    bardo.text_with(Text::MissedCancelConfirm, &[("network", &network)]),
                    cx,
                ))
                .child(
                    h_flex()
                        .gap_2()
                        .justify_end()
                        .child(back("missed-keep", Text::MissedKeep))
                        .child(
                            kit::button(
                                "missed-cancel-yes",
                                tr(bardo, Text::MissedCancelYes),
                                kit::Rank::Danger,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| {
                                    this.missed_action(
                                        publication,
                                        MissedAction::Cancel,
                                        window,
                                        cx,
                                    );
                                },
                            )),
                        ),
                ),
        };
        Some(
            kit::card(cx)
                .p_3()
                .gap_2()
                .border_color(look(cx).tokens.accent_edge)
                // The second press of a double click lands here, where the
                // first one opened this: the keyboard stays on the date.
                .on_mouse_down(MouseButton::Left, |event, window, _| {
                    if event.click_count > 1 {
                        window.prevent_default();
                    }
                })
                .child(editor)
                .into_any_element(),
        )
    }

    /// The review: what goes, where, and the choices the user makes.
    fn upload_card(
        &self,
        review: &UploadReview,
        choices: UploadChoices,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let unseen = self
            .run_ahead
            .update(cx, |panel, cx| panel.unseen_notice("upload-unseen", cx))
            .map(|notice| kit::standing(notice, cx));
        let bardo = self.bardo.read(cx);
        let reel = review.is_reel();
        let draft = review.is_draft();
        let post_only = review.is_post();
        // A Reel and an X post are made by Bardo once processed, at once
        // or at their time in Bardo.
        let made_by_bardo = reel || post_only;
        let network = bardo.text(Text::NetworkName(review.network)).into_owned();
        let with_network = |text: Text| bardo.text_with(text, &[("network", &network)]);
        let row = |name: Text, value: AnyElement| {
            v_flex()
                .gap_1()
                .child(label(tr(bardo, name)))
                .child(value)
                .into_any_element()
        };
        let text = |value: String| {
            div()
                .text_body()
                .child(SharedString::from(value))
                .into_any_element()
        };

        let mut card = kit::card(cx)
            .p_3()
            .gap_3()
            .border_color(look(cx).tokens.accent_edge)
            .child(
                div()
                    .text_heading()
                    .font_semibold()
                    .child(SharedString::from(with_network(Text::UploadReviewTitle))),
            )
            .children(unseen);
        if let Some(render) = &review.render {
            let (width, height) = render.preset.dimensions();
            card = card.child(row(
                Text::UploadFieldFile,
                text(format!(
                    "{} · {width}×{height} · {} · {}",
                    render.file,
                    clock(render.duration),
                    bardo.render_file_line(render)
                )),
            ));
        }
        card = card.child(row(
            if reel || draft || post_only {
                Text::UploadFieldAccount
            } else {
                Text::UploadFieldChannel
            },
            text(account_line(
                review.channel().unwrap_or_default(),
                &review.handle,
            )),
        ));
        if let Some(post) = &review.post {
            if let Some(title) = &post.title {
                card = card.child(row(Text::MetadataFieldTitle, text(title.clone())));
            }
            if let Some(description) = &post.text {
                card = card.child(row(
                    if reel {
                        Text::UploadFieldCaption
                    } else if draft {
                        Text::UploadFieldDraftCaption
                    } else if post_only {
                        Text::UploadFieldPostText
                    } else {
                        Text::MetadataFieldDescription
                    },
                    kit::well(cx)
                        .text_caption()
                        .child(SharedString::from(description.clone()))
                        .into_any_element(),
                ));
            }
            // A Reel's, a TikTok's or an X post's hashtags are in its text.
            if !reel && !draft && !post_only {
                card = card.child(row(Text::MetadataFieldTags, text(post.tags.join(", "))));
            }
        }
        // What a long video's post goes without (#856).
        card = card.children(
            self.lacks_notices("upload", &review.lacks, cx)
                .into_iter()
                .map(|notice| kit::standing(notice, cx)),
        );
        // What the AI review left open on these texts (#796): said, and
        // held against nothing.
        card = card.children(
            super::open_notes(bardo, review.open_notes)
                .map(|said| kit::notice(Tone::Info, said, cx)),
        );
        // Where the credits go (#442): the text above already ends with
        // them, or with the line pointing at the card.
        let credits = credits_line(bardo, review);
        if let Some(credits) = credits {
            card = card.child(row(Text::CreditsTitle, text(credits.to_string())));
        }
        // What a custom bank's description read each licence as (#443).
        if !review.claims.is_empty() {
            let claims = review
                .claims
                .iter()
                .map(|claim| bardo.licence_claim(claim))
                .collect::<Vec<_>>()
                .join("\n");
            card = card.child(row(Text::CreditsClaimsTitle, text(claims)));
        }

        let visibility = kit::segmented(
            "upload-visibility",
            Visibility::ALL.map(|visibility| tr(bardo, Text::VisibilityName(visibility))),
            Visibility::ALL
                .into_iter()
                .position(|visibility| visibility == choices.visibility),
            cx.listener(|this, picked: &usize, _, cx| {
                if let Some(visibility) = Visibility::ALL.get(*picked) {
                    let visibility = *visibility;
                    this.change_upload(|choices| choices.visibility = visibility, cx);
                }
            }),
            cx,
        );
        let scheduled = self.upload_scheduled;
        let when = kit::segmented(
            "upload-when",
            [
                tr(bardo, Text::UploadWhenNow),
                tr(bardo, Text::UploadWhenSchedule),
            ],
            Some(usize::from(scheduled)),
            cx.listener(|this, picked: &usize, _, cx| {
                this.upload_scheduled = *picked == 1;
                this.schedule_problem = None;
                cx.notify();
            }),
            cx,
        );
        let screen = cx.entity().downgrade();
        // The tour's scheduling step: when it goes, or the draft's notice.
        let scroll = Some(&self.publish_scroll);
        let timing = |element: AnyElement| {
            kit::anchor_in(TourAnchor::Control(Control::UploadWhen), element, scroll)
        };
        if draft {
            // TikTok takes the video only; the rest is the creator's, in
            // the app.
            card = card.child(timing(
                kit::notice(Tone::Info, tr(bardo, Text::UploadDraftNotice), cx).into_any_element(),
            ));
        } else if made_by_bardo {
            if reel {
                card = card.child(self.cover_field(cx));
            }
            card = card.child(timing(row(
                Text::UploadFieldWhen,
                h_flex().child(when).into_any_element(),
            )));
            if scheduled {
                card = card.child(self.schedule_fields(cx)).child(kit::notice(
                    Tone::Info,
                    with_network(if bardo.background_agent_on() {
                        Text::UploadReelScheduleHintAgent
                    } else {
                        Text::UploadReelScheduleHint
                    }),
                    cx,
                ));
            }
        } else {
            card = card.child(timing(row(
                Text::UploadFieldWhen,
                h_flex().child(when).into_any_element(),
            )));
            if scheduled {
                card = card.child(self.schedule_fields(cx)).child(muted(
                    cx,
                    SharedString::from(with_network(Text::ScheduleHint)),
                ));
            } else {
                card = card.child(row(
                    Text::UploadFieldVisibility,
                    h_flex().child(visibility).into_any_element(),
                ));
            }
        }
        if reel {
            let feed = kit::checkbox(
                "upload-feed",
                tr(bardo, Text::UploadShareToFeed),
                choices.share_to_feed,
            )
            .on_click({
                let screen = screen.clone();
                move |checked: &bool, _, cx| {
                    let checked = *checked;
                    let _ = screen.update(cx, |this, cx| {
                        this.change_upload(|choices| choices.share_to_feed = checked, cx)
                    });
                }
            });
            // A checkbox holds no focus: what it does always shows
            // under it (#558).
            card = card.child(
                v_flex()
                    .gap_1()
                    .child(h_flex().child(feed))
                    .child(guide::note(
                        bardo,
                        "upload-feed-more",
                        tr(bardo, Text::UploadShareToFeedHint),
                        guide::refs::INSTAGRAM_UPLOAD,
                        cx,
                    )),
            );
        }

        let kids = kit::checkbox(
            "upload-kids",
            tr(bardo, Text::UploadMadeForKids),
            choices.made_for_kids,
        )
        .on_click({
            let screen = screen.clone();
            move |checked: &bool, _, cx| {
                let checked = *checked;
                let _ = screen.update(cx, |this, cx| {
                    this.change_upload(|choices| choices.made_for_kids = checked, cx)
                });
            }
        });
        if !reel && !draft && !post_only {
            card = card.child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(kids)
                    .child(guide::info(
                        bardo,
                        "upload-kids-info",
                        tr(bardo, Text::UploadMadeForKidsHint),
                        guide::refs::YOUTUBE_UPLOAD,
                    )),
            );
        }
        if let Some((file, path)) = review.thumbnail.as_ref().filter(|_| !reel && !draft) {
            let send = kit::checkbox(
                "upload-thumbnail",
                tr(bardo, Text::UploadThumbnail),
                choices.thumbnail,
            )
            .on_click({
                let screen = screen.clone();
                move |checked: &bool, _, cx| {
                    let checked = *checked;
                    let _ = screen.update(cx, |this, cx| {
                        this.change_upload(|choices| choices.thumbnail = checked, cx)
                    });
                }
            });
            card = card.child(
                v_flex()
                    .gap_1()
                    .child(
                        h_flex()
                            .gap_1()
                            .items_center()
                            .child(send)
                            .child(guide::info(
                                bardo,
                                "upload-thumbnail-info",
                                tr(bardo, Text::UploadThumbnailHint),
                                guide::refs::UPLOADING_THUMBNAIL,
                            )),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                img(path.clone())
                                    .w(kit::scaled(128.))
                                    .h(kit::scaled(72.))
                                    .object_fit(ObjectFit::Cover)
                                    .rounded_sm(),
                            )
                            .child(muted(cx, SharedString::from(file.clone()))),
                    ),
            );
        }
        let (synthetic_label, synthetic_hint) = if reel {
            (Text::UploadAiLabel, Text::UploadAiLabelHint)
        } else if post_only {
            (Text::UploadPostAiLabel, Text::UploadPostAiLabelHint)
        } else if draft {
            (Text::UploadDraftAiLabel, Text::UploadDraftAiLabelHint)
        } else {
            (Text::UploadSynthetic, Text::UploadSyntheticHint)
        };
        let synthetic = kit::checkbox(
            "upload-synthetic",
            tr(bardo, synthetic_label),
            choices.synthetic,
        )
        .on_click({
            let screen = screen.clone();
            move |checked: &bool, _, cx| {
                let checked = *checked;
                let _ = screen.update(cx, |this, cx| {
                    this.change_upload(|choices| choices.synthetic = checked, cx)
                });
            }
        });
        card = card.child(
            v_flex()
                .gap_1()
                .child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(synthetic)
                        .child(guide::info(
                            bardo,
                            "upload-synthetic-info",
                            tr(bardo, synthetic_hint),
                            guide::refs::UPLOADING_DISCLOSURE,
                        )),
                )
                .when(review.voice_disclosure, |column| {
                    column.child(muted(cx, tr(bardo, Text::UploadSyntheticOn)))
                })
                .children(
                    super::found_scenes::synthetic_reasons(bardo, &review.synthetic_reasons)
                        .into_iter()
                        .chain(super::found_scenes::reuse_notice(
                            bardo,
                            review.reuse.as_ref(),
                        ))
                        .map(|notice| kit::standing(notice, cx)),
                ),
        );
        let excerpts = self.excerpts_notice(
            "upload-excerpts",
            review.project,
            None,
            review.excerpts.as_ref(),
            cx,
        );
        let alike = self.variety_notice("upload-variety", review.variety.as_ref(), cx);
        card = card.children(
            excerpts
                .into_iter()
                .chain(alike)
                .map(|notice| kit::standing(notice, cx)),
        );

        if let Some(replaced) = &review.replaces {
            let text = if replaced.upload().is_some() {
                Text::UploadReplaceUpload
            } else {
                Text::UploadReplacePost
            };
            let replace = kit::checkbox(
                "upload-replace",
                SharedString::from(with_network(text)),
                choices.replace,
            )
            .on_click(move |checked: &bool, _, cx| {
                let checked = *checked;
                let _ = screen.update(cx, |this, cx| {
                    this.change_upload(|choices| choices.replace = checked, cx)
                });
            });
            card = card.child(replace);
        }

        // An ad: its commercial disclosure and what the user acknowledges.
        let ad_left = review.ad.as_ref().map_or(0, |ad| self.ad_left(ad));
        if let Some(ad) = &review.ad {
            card = card.child(self.commercial_section(review, ad, cx));
            if let Some(items) = self.ad_items("upload-ad-item", ad, cx) {
                card = card.child(items);
            }
        }
        let bardo = self.bardo.read(cx);
        let network = bardo.text(Text::NetworkName(review.network)).into_owned();
        let with_network = |text: Text| bardo.text_with(text, &[("network", &network)]);
        if let Some(note) = review
            .cost
            .as_ref()
            .and_then(|estimate| review_cost(bardo, estimate, Text::UploadPostCost, cx))
        {
            card = card.child(
                h_flex()
                    .gap_1()
                    .items_start()
                    .child(div().flex_1().min_w_0().child(note))
                    .child(guide::info(
                        bardo,
                        "upload-cost-info",
                        tr(bardo, Text::UploadPostCostHint),
                        guide::refs::X_COSTS,
                    )),
            );
        }
        card = card.child(kit::notice(
            Tone::Warning,
            with_network(if reel {
                Text::UploadReelIrreversible
            } else if post_only {
                Text::UploadPostIrreversible
            } else if draft {
                Text::UploadDraftIrreversible
            } else {
                Text::UploadIrreversible
            }),
            cx,
        ));
        // The post reaches X's budget: the user confirms it goes anyway.
        let unsaved = self.shown_post_unsaved(cx);
        if let Some(estimate) = self.upload_budget_ask.as_ref().filter(|_| !unsaved) {
            card = card.child(budget_question(
                "upload-budget",
                bardo,
                estimate,
                cx,
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.change_upload(|choices| choices.budget = BudgetConsent::Confirmed, cx);
                    this.confirm_upload(window, cx);
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.upload_budget_ask = None;
                    cx.notify();
                }),
            ));
        }
        // What goes is what is saved, and the page shows the edits (#953).
        card = card.children(unsaved.then(|| {
            kit::notice(Tone::Warning, tr(bardo, Text::UploadSaveFirst), cx)
                .debug_selector(|| "upload-save-first".into())
        }));
        let ready = (review.replaces.is_none() || choices.replace) && !unsaved;
        card = card.child(
            kit::buttons()
                .justify_end()
                .child(
                    kit::button("upload-back", tr(bardo, Text::UploadBack), kit::Rank::Quiet)
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.upload_draft = None;
                            this.upload_budget_ask = None;
                            cx.notify();
                        })),
                )
                .child(
                    kit::paid(
                        "upload-confirm",
                        tr(
                            bardo,
                            if draft {
                                Text::UploadDraftStart
                            } else if made_by_bardo && scheduled {
                                Text::UploadReelStartScheduled
                            } else if reel {
                                Text::UploadReelStart
                            } else if post_only {
                                Text::UploadPostStart
                            } else if scheduled {
                                Text::UploadStartScheduled
                            } else {
                                Text::UploadStart
                            },
                        ),
                        kit::lead_if(
                            !(!ready || ad_left > 0 || self.upload_budget_ask.is_some()),
                            kit::Lead::Decision,
                        ),
                        review
                            .cost
                            .as_ref()
                            .and_then(|estimate| usual_price(bardo, estimate)),
                    )
                    .disabled(!ready || ad_left > 0 || self.upload_budget_ask.is_some())
                    .on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| {
                            this.confirm_upload(window, cx);
                        },
                    )),
                ),
        );
        card.into_any_element()
    }

    /// A Reel's cover time, typed, and why it cannot be used.
    fn cover_field(&self, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        v_flex()
            .gap_1()
            .child(label(tr(bardo, Text::UploadFieldCover)))
            .child(
                div().w(kit::scaled(110.)).child(
                    kit::input(&self.upload_cover).called(tr(bardo, Text::UploadFieldCover)),
                ),
            )
            .children(
                self.cover_problem
                    .map(|problem| kit::field_answer(problem, bardo, cx)),
            )
            // What to type, while the field holds the focus (#558).
            .children(self.on_field.cover.then(|| {
                guide::note(
                    bardo,
                    "upload-cover-more",
                    tr(bardo, Text::UploadCoverHint),
                    guide::refs::INSTAGRAM_UPLOAD,
                    cx,
                )
            }))
            .into_any_element()
    }
}
