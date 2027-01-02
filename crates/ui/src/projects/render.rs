//! The Render stage of the projects screen (#27): the review before the
//! final render. The cut's figures (length, frame, mix loudness,
//! captions) lead; every network account of the channel is a target in
//! its render preset, with its checks, and the picked one opens in the
//! inspector with its encoder and last file. Checking the machine's
//! encoders and measuring the mix take a few seconds of ffmpeg, so they
//! run off the UI thread when the stage opens; what they found is kept
//! while the cut stays the same. Rendering is irreversible in time: the
//! Render button asks for confirmation, then queues one job that the
//! stage follows (progress, cancel, resume).

use std::rc::Rc;

use crate::kit::Checkbox;
use bardo_app::bardo_domain::{
    AspectRatio, Gate, GateLevel, Job, JobState, NetworkAccountFieldError, NetworkAccountId,
    PresetOverrides, RenderId, RenderSettingsDraft, Resolution, UnseenThing, VideoCodec,
    VideoProjectId,
};
use bardo_app::{
    Bardo, Control, PacingNotice, RenderError, RenderReview, RenderTarget, Stage, Text, TourAnchor,
    render_job_files,
};
use gpui_kit::component::input::InputState;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Disableable as _, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, Entity, SharedString, Window, div, point, px};

use super::{EditorAt, OpenEditor, ProjectsScreen, clock};
use crate::appearance::look;
use crate::empties;
use crate::guide;
use crate::icons::Lucide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::parts::{
    Action, Collection, CollectionKind, EmptyState, Figure, Inspector, Notice, OnKey, ScreenParts,
    Tile,
};
use crate::shell::tr;

/// How a target stands in the review.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TargetState {
    /// The machine's encoders and the mix are not known yet.
    Checking,
    Blocked,
    /// Renders, with this many warnings to look at.
    Warnings(usize),
    Ready,
}

fn target_state(review: &RenderReview, target: &RenderTarget) -> TargetState {
    if !review.is_checked() {
        TargetState::Checking
    } else if !target.can_render() {
        TargetState::Blocked
    } else if target.gates.is_empty() {
        TargetState::Ready
    } else {
        TargetState::Warnings(target.gates.len())
    }
}

fn state_chip(bardo: &Bardo, state: TargetState, cx: &App) -> AnyElement {
    match state {
        TargetState::Checking => kit::chip(Tone::Neutral, tr(bardo, Text::RenderStateChecking), cx),
        TargetState::Blocked => kit::chip(Tone::Danger, tr(bardo, Text::RenderStateBlocked), cx),
        TargetState::Warnings(n) => kit::chip(
            Tone::Warning,
            bardo.text_with(Text::RenderStateWarnings, &[("n", &n.to_string())]),
            cx,
        ),
        TargetState::Ready => kit::chip(Tone::Success, tr(bardo, Text::RenderStateReady), cx),
    }
    .into_any_element()
}

/// A gate as a line: its level as a chip, then what it means.
fn gate_line(bardo: &Bardo, gate: &Gate, cx: &App) -> AnyElement {
    let (tone, level) = match gate.level() {
        GateLevel::Blocking => (Tone::Danger, Text::GateBlocks),
        GateLevel::Warning => (Tone::Warning, Text::GateWarning),
    };
    h_flex()
        .gap_2()
        .items_start()
        .child(kit::chip(tone, tr(bardo, level), cx))
        .child(
            div()
                .min_w_0()
                .text_body()
                .child(SharedString::from(bardo.gate_text(gate))),
        )
        .into_any_element()
}

fn field_label(text: SharedString) -> gpui_kit::Div {
    div().text_caption().font_semibold().child(text)
}

fn is_running(job: Option<&Job>) -> bool {
    job.is_some_and(|job| job.state().is_active())
}

impl ProjectsScreen {
    /// Reads the project's render review and summary, with what the last
    /// check found when it was about this cut.
    pub(super) fn load_render(&mut self, id: VideoProjectId, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        self.render_summary = bardo.render_summary(id).ok();
        self.render_review = match bardo.render_review(id) {
            Ok(review) => Some(match &self.render_found {
                Some(found) => review.checked(found),
                None => review,
            }),
            Err(RenderError::NoCut) => None,
            Err(error) => {
                self.render_error = Some(error.message());
                None
            }
        };
        self.ensure_render_checked(cx);
    }

    /// Starts checking the review when the Render stage is on screen and
    /// nothing found so far is about this cut.
    pub(super) fn ensure_render_checked(&mut self, cx: &mut Context<Self>) {
        let unchecked = self
            .render_review
            .as_ref()
            .is_some_and(|review| !review.is_checked());
        if self.stage == Stage::Render
            && unchecked
            && self.render_checking.is_none()
            && !self.render_check_failed
        {
            self.check_render(cx);
        }
    }

    /// Whether the render review is still trying the encoders and
    /// measuring the mix.
    #[cfg(feature = "showcase")]
    pub(crate) fn is_checking_render(&self) -> bool {
        self.render_checking.is_some()
    }

    /// Tries the encoders and measures the mix off the UI thread.
    fn check_render(&mut self, cx: &mut Context<Self>) {
        let Some(review) = self.render_review.as_ref() else {
            return;
        };
        let project = review.project;
        let checks = self.bardo.read(cx).render_checks(review);
        self.render_check_failed = false;
        self.render_checking = Some(cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { checks.run() })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.render_checking = None;
                if this.project != Some(project) {
                    return;
                }
                match found {
                    Ok(found) => {
                        this.render_review = this
                            .render_review
                            .take()
                            .map(|review| review.checked(&found));
                        this.render_found = Some(found);
                        // The cut moved while this one was checked (a scene
                        // was composed): the new one is checked in turn.
                        this.ensure_render_checked(cx);
                    }
                    Err(_) => {
                        this.render_check_failed = true;
                        this.render_error = Some(Text::RenderCheckFailed);
                    }
                }
                cx.notify();
            });
        }));
    }

    fn check_render_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.render_found = None;
        self.render_check_failed = false;
        self.render_error = None;
        self.render_checking = None;
        self.load(window, cx);
        cx.notify();
    }

    /// The networks ticked: what the count says and what the render makes.
    pub(super) fn chosen_targets(&self) -> Vec<NetworkAccountId> {
        (self.render_review.as_ref())
            .map(|review| review.ticked(&self.render_choices))
            .unwrap_or_default()
    }

    /// Composes what the render waits for, free, on the computer.
    fn compose_waiting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.render_review.as_ref().map(|review| review.project) else {
            return;
        };
        let started = self.bardo.read(cx).compose_missing_shots(project);
        self.render_error = started.err().map(|error| error.message());
        self.load(window, cx);
        cx.notify();
    }

    /// Opens Render on the network of `account`, to render it again (#962).
    pub(super) fn show_render_target(
        &mut self,
        account: NetworkAccountId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_stage(Stage::Render, window, cx);
        self.selected_target = Some(account);
        self.fill_render_settings(false, window, cx);
        cx.notify();
    }

    pub(super) fn toggle_target(
        &mut self,
        account: NetworkAccountId,
        include: bool,
        cx: &mut Context<Self>,
    ) {
        self.render_choices.retain(|(id, _)| *id != account);
        self.render_choices.push((account, include));
        self.confirm_render = false;
        cx.notify();
    }

    fn start_render(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_render = false;
        // The file played may be the one that is replaced.
        self.rest_stage_video(window, cx);
        let Some(review) = self.render_review.as_ref() else {
            return;
        };
        let chosen = self.chosen_targets();
        match self.bardo.read(cx).start_render(review, &chosen) {
            // The next review chooses again from what is out of date.
            Ok(_) => {
                self.render_choices.clear();
                self.render_error = None;
            }
            Err(error) => self.render_error = Some(error.message()),
        }
        self.load(window, cx);
        cx.notify();
    }

    fn render_job_action(&mut self, resume: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(job) = self.render_summary.as_ref().and_then(|s| s.job.as_ref()) else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let result = if resume {
            bardo.retry_job(job.id())
        } else {
            bardo.cancel_job(job.id())
        };
        if result.is_err() {
            self.render_error = Some(Text::RenderNotLoaded);
        }
        self.load(window, cx);
        cx.notify();
    }

    /// The target in the inspector: the picked one, else the first.
    pub(super) fn shown_target<'a>(&self, review: &'a RenderReview) -> Option<&'a RenderTarget> {
        review
            .targets
            .iter()
            .find(|target| Some(target.account) == self.selected_target)
            .or(review.targets.first())
    }

    /// Picks the network the file `render` is of, with its inspector at the
    /// top.
    pub(super) fn pick_render(
        &mut self,
        render: RenderId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let account = self.render_review.as_ref().and_then(|review| {
            let of =
                |target: &&RenderTarget| target.last.as_ref().is_some_and(|last| last.id == render);
            review.targets.iter().find(of).map(|target| target.account)
        });
        if account.is_some() {
            self.selected_target = account;
            self.page_scroll.set_offset(point(px(0.), px(0.)));
            self.fill_render_settings(false, window, cx);
        }
    }

    /// The Render stage: the cut's figures, the toolbar, what happened and
    /// the cut's own checks, the targets, and the picked one.
    pub(super) fn render_parts(&self, parts: &mut ScreenParts, cx: &mut Context<Self>) {
        let Some(review) = self.render_review.as_ref() else {
            let bardo = self.bardo.read(cx);
            parts.notices.extend(
                self.render_error
                    .map(|error| kit::said(Tone::Danger, error, bardo, cx).into_any_element()),
            );
            return;
        };
        let shown = self.shown_target(review);
        self.drawn.note(|drawn| {
            drawn.render = Some(bardo_app::RenderShown {
                settings: shown.is_some(),
            })
        });
        let job = self.render_summary.as_ref().and_then(|s| s.job.as_ref());
        parts.summary = self.render_figures(review, cx);
        parts.toolbar = Some(self.render_toolbar(review, job, cx));
        parts.notices.extend(self.render_notices(review, cx));
        (parts.attention.notices).extend(self.render_warnings(review, job, cx));
        parts.collection = Some(self.render_targets(review, job, cx));
        parts.inspector = shown.map(|target| self.target_inspector(review, target, job, cx));
        parts.scroll = Some(self.page_scroll.clone());
    }

    fn render_figures(&self, review: &RenderReview, cx: &App) -> Vec<Figure> {
        let bardo = self.bardo.read(cx);
        let cut = &review.cut;
        let (loudness, unit) = match &cut.mix {
            Some(mix) => bardo.loudness_figure(mix),
            None => (bardo.text(Text::RenderMeasuring).into_owned(), None),
        };
        let mut loudness = Figure::new(tr(bardo, Text::RenderFigureLoudness), loudness);
        loudness.beside = unit.map(SharedString::from);
        if cut.mix.is_some_and(|mix| mix.is_silent()) {
            loudness.tone = Some(Tone::Warning);
        }
        let mut captions = Figure::new(
            tr(bardo, Text::RenderFigureCaptions),
            tr(
                bardo,
                match (cut.captions_shown, cut.has_captions) {
                    (false, _) => Text::RenderCaptionsOff,
                    (true, true) => Text::RenderCaptionsOn,
                    (true, false) => Text::RenderCaptionsNone,
                },
            ),
        );
        if !cut.captions_shown {
            captions.tone = Some(Tone::Warning);
        }
        vec![
            Figure::new(tr(bardo, Text::RenderFigureLength), clock(cut.duration)),
            Figure::new(tr(bardo, Text::RenderFigureFrame), cut.aspect.code()),
            loudness,
            captions,
        ]
    }

    /// What the stage does: how many are chosen, then render (or the
    /// running render's progress and cancel, or resume).
    fn render_toolbar(
        &self,
        review: &RenderReview,
        job: Option<&Job>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // An export copies the rendered files: rendering waits for it.
        let exporting = is_running(
            self.export_summary
                .as_ref()
                .and_then(|summary| summary.job.as_ref()),
        );
        let chosen = self.chosen_targets().len();
        // What the whole render waits for: the ticks stay, the button goes.
        let waited_for = review.scenes_waited_for();
        let held = exporting || review.renderable().is_empty();
        let running = is_running(job);
        let stopped = job.is_some_and(|job| {
            matches!(job.state(), JobState::Failed | JobState::Cancelled) && job.can_retry()
        });
        let bardo = self.bardo.read(cx);
        let mut row = h_flex().gap_2().flex_wrap().items_center();
        if review.is_checked() && !running {
            let mut says = bardo.text_with(
                Text::RenderChosen,
                &[
                    ("n", &chosen.to_string()),
                    ("total", &review.targets.len().to_string()),
                ],
            );
            let waits = match waited_for {
                0 => exporting.then(|| bardo.text(Text::RenderWaitsExport).into_owned()),
                1 => Some(bardo.text_with(Text::RenderWaitsScene, &[("n", "1")])),
                n => Some(bardo.text_with(Text::RenderWaitsScenes, &[("n", &n.to_string())])),
            };
            if let Some(waits) = waits {
                says = format!("{says} · {waits}");
            }
            row = row.child(
                div()
                    .min_w_0()
                    .text_body()
                    .text_color(look(cx).tokens.text2)
                    .child(kit::dotted(says)),
            );
        }
        // The scenes' own job makes what is waited for.
        if review.composing && waited_for > 0 && !running {
            row = row.child(
                h_flex()
                    .min_w_0()
                    .gap_2()
                    .child(div().flex_none().child(Spinner::new().small()))
                    .child(
                        div()
                            .min_w_0()
                            .text_body()
                            .child(tr(bardo, Text::RenderComposing)),
                    ),
            );
        }
        if self.render_checking.is_some() {
            row = row.child(
                h_flex()
                    .min_w_0()
                    .gap_2()
                    .child(div().flex_none().child(Spinner::new().small()))
                    .child(
                        div()
                            .min_w_0()
                            .text_body()
                            .child(tr(bardo, Text::RenderChecking)),
                    ),
            );
        }
        row = row.child(div().flex_1());
        if let Some(job) = job.filter(|_| running) {
            let (done, total) = render_job_files(job);
            row = row
                .child(div().text_body().child(SharedString::from(bardo.text_with(
                    Text::RenderRunning,
                    &[
                        ("done", &(done + 1).min(total.max(1)).to_string()),
                        ("total", &total.to_string()),
                    ],
                ))))
                .child(div().w(kit::scaled(160.)).child(kit::progress(
                    "render-progress",
                    job.progress().permille() as f32 / 10.0,
                    None,
                    cx,
                )))
                .child(
                    kit::button(
                        "render-cancel",
                        tr(bardo, Text::CancelJob),
                        kit::Rank::Secondary,
                    )
                    .on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| {
                            this.render_job_action(false, window, cx);
                        },
                    )),
                );
            return row.into_any_element();
        }
        let checkable =
            self.render_checking.is_none() && (review.is_checked() || self.render_check_failed);
        if checkable {
            row = row.child(kit::line_start(
                kit::button(
                    "render-check-again",
                    tr(bardo, Text::RenderCheckAgain),
                    kit::Rank::Quiet,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.check_render_again(window, cx);
                })),
            ));
        }
        if stopped && !exporting {
            row = row.child(
                kit::button(
                    "render-resume",
                    tr(bardo, Text::RenderResume),
                    kit::Rank::Secondary,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.render_job_action(true, window, cx);
                })),
            );
        }
        let composable = review.composable();
        if composable > 0 && !review.composing {
            row = row.child(
                kit::button(
                    "render-compose",
                    SharedString::from(
                        bardo.text_with(Text::ComposeScenes, &[("n", &composable.to_string())]),
                    ),
                    kit::Lead::NextStep,
                )
                .debug_selector(|| "render-compose".into())
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.compose_waiting(window, cx);
                })),
            );
        }
        if chosen > 0 && !self.confirm_render && !held {
            row = row.child(
                kit::button(
                    "render-start",
                    SharedString::from(
                        bardo.text_with(Text::RenderStart, &[("n", &chosen.to_string())]),
                    ),
                    kit::Lead::NextStep,
                )
                .debug_selector(|| "render-start".into())
                .taking_focus(&self.render_back)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.confirm_render = true;
                    // This button goes away: the keyboard goes to the answer.
                    this.render_answer.set(true);
                    cx.notify();
                })),
            );
        }
        if review.leads_to_publish(chosen) {
            row = row.child(
                kit::button(
                    "render-to-publish",
                    tr(bardo, Text::RenderToPublish),
                    kit::Lead::NextStep,
                )
                .debug_selector(|| "render-to-publish".into())
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    // From its top, where what leads there is.
                    this.publish_scroll.set_offset(point(px(0.), px(0.)));
                    this.show_stage(Stage::Publish, window, cx);
                })),
            );
        }
        row.into_any_element()
    }

    /// What happened (an error, a stopped render), the confirmation, and
    /// the checks about the cut itself.
    fn render_notices(&self, review: &RenderReview, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut notices = Vec::new();
        // Asked only while there is something to start: a scene that began to
        // wait since holds the question too.
        if self.confirm_render && !review.renderable().is_empty() {
            notices.push(self.render_confirm(review, cx));
        }
        let bardo = self.bardo.read(cx);
        if let Some(error) = self.render_error {
            notices.push(kit::said(Tone::Danger, error, bardo, cx).into_any_element());
        }
        // The product in use waits for its check (#279), a picture is gone
        // (#826), a custom scene waits for its page or its clip (#741):
        // nothing renders until the user sees to it. What Bardo composes by
        // itself is in the toolbar, with its button.
        let listed = |scenes: &[usize]| {
            (scenes.iter())
                .map(|index| (index + 1).to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let missing = &review.scenes_missing_pictures;
        let holds = [
            (
                "render-unchecked",
                &review.unchecked_products,
                Text::RenderProductUncheckedScenes,
            ),
            (
                "render-missing",
                missing,
                match missing.len() {
                    1 => Text::RenderScenesMissingOne,
                    _ => Text::RenderScenesMissing,
                },
            ),
            (
                "render-custom",
                &review.custom_scenes,
                Text::RenderCustomScenes,
            ),
            (
                "render-three-d",
                &review.three_d_scenes,
                Text::RenderThreeDScenes,
            ),
        ];
        for (id, scenes, says) in holds {
            let Some(&first) = scenes.first() else {
                continue;
            };
            let says = bardo.text_with(says, &[("scenes", &listed(scenes))]);
            let see = bardo.text_with(Text::RenderSeeScene, &[("n", &(first + 1).to_string())]);
            notices.push(kit::standing(
                Notice::brief(id, Tone::Danger, says).action(Action::on(
                    id,
                    see,
                    kit::Rank::Quiet,
                    cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.show_scene(first, window, cx);
                    }),
                )),
                cx,
            ));
        }
        // A gate that blocks says why the button is off.
        notices.extend(
            (review.gates.iter())
                .filter(|gate| gate.blocks())
                .map(|gate| gate_line(bardo, gate, cx)),
        );
        notices
    }

    /// What the render warns of, for the attention line (#899): how the
    /// last one ended, the gates that hold nothing, and what the cut shows
    /// of others or of a machine.
    fn render_warnings(
        &self,
        review: &RenderReview,
        job: Option<&Job>,
        cx: &mut Context<Self>,
    ) -> Vec<Notice> {
        // Composing what the render waits for failed: said here too, where
        // its button is.
        let compose_failed = (self.scenes.as_ref())
            .and_then(|view| view.job.as_ref())
            .filter(|job| job.state() == JobState::Failed && review.composable() > 0)
            .and_then(|job| self.scenes_job(job, cx));
        let bardo = self.bardo.read(cx);
        let mut notices: Vec<Notice> = compose_failed.into_iter().collect();
        match job.map(|job| (job.state(), job)) {
            Some((JobState::Failed, job)) => notices.push(Notice::failed(
                "render-failure",
                tr(bardo, Text::RenderStopped),
                job.failure(),
                bardo,
            )),
            Some((JobState::Cancelled, _)) => notices.push(Notice::new(
                "render-cancelled",
                Tone::Warning,
                tr(bardo, Text::AttentionRenderCancelled),
                tr(bardo, Text::RenderCancelled),
            )),
            _ => {}
        }
        for (ix, gate) in review.gates.iter().enumerate() {
            if gate.blocks() {
                continue;
            }
            let notice = Notice::new(
                SharedString::from(format!("render-gate-{ix}")),
                Tone::Warning,
                bardo.gate_short(gate),
                bardo.gate_text(gate),
            );
            notices.push(match (gate, &review.pacing) {
                (Gate::StillStretches { .. }, Some(pacing)) => {
                    notice.body(self.render_stretches(review.project, pacing, cx))
                }
                (Gate::QuickVersions(_), _) if let Some(&first) = review.quick_versions.first() => {
                    let n = (first + 1).to_string();
                    notice.action(Action::on(
                        "render-quick",
                        bardo.text_with(Text::RenderSeeScene, &[("n", &n)]),
                        kit::Rank::Quiet,
                        cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.show_scene(first, window, cx);
                        }),
                    ))
                }
                (Gate::NoMusic, _) => notice.action(self.music_action("render-music", cx)),
                _ => notice,
            });
        }
        notices.extend(super::found_scenes::reuse_notice(
            bardo,
            review.reuse.as_ref(),
        ));
        notices.extend(self.excerpts_notice(
            "render-excerpts",
            review.project,
            None,
            review.excerpts.as_ref(),
            cx,
        ));
        notices.extend(super::found_scenes::synthetic_reasons(
            bardo,
            &review.synthetic_reasons,
        ));
        notices
    }

    /// Where the picture stands still for too long (#475), under its gate:
    /// each stretch opens the editor there.
    fn render_stretches(
        &self,
        project: VideoProjectId,
        pacing: &PacingNotice,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let all = self.stretches_shown == Some(project);
        let rows = pacing
            .listed(all, None)
            .into_iter()
            .map(|(index, stretch)| {
                let at = stretch.at;
                kit::link(
                    ("render-stretch", index),
                    bardo.still_stretch_text(&stretch),
                )
                .tooltip(tr(bardo, Text::PacingOpen))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.pause_control();
                    cx.emit(OpenEditor {
                        project,
                        at: EditorAt::Still(at),
                    });
                }))
            });
        let more = pacing.is_long().then(|| {
            let n = pacing.stretches.len().to_string();
            kit::link(
                "render-stretches-all",
                if all {
                    tr(bardo, Text::PacingShowFewer)
                } else {
                    SharedString::from(bardo.text_with(Text::PacingShowAll, &[("n", &n)]))
                },
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.stretches_shown = (!all).then_some(project);
                cx.notify();
            }))
        });
        v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(
                        div()
                            .min_w_0()
                            .text_caption()
                            .child(SharedString::from(bardo.pacing_basis_text(pacing))),
                    )
                    .child(guide::info(
                        bardo,
                        "render-pacing-info",
                        tr(bardo, Text::PacingHint),
                        guide::refs::EDITOR_PACING,
                    )),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_x_3()
                    .gap_y_1()
                    .children(rows)
                    .children(more),
            )
            .into_any_element()
    }

    /// Asks before the render starts: how many files, that it replaces the
    /// last ones, and the warnings left.
    fn render_confirm(&self, review: &RenderReview, cx: &mut Context<Self>) -> AnyElement {
        let chosen = self.chosen_targets();
        let warnings = review.gates.len()
            + review
                .targets
                .iter()
                .filter(|target| chosen.contains(&target.account))
                .map(|target| target.gates.len())
                .sum::<usize>();
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        kit::card(cx)
            .p_4()
            .gap_2()
            .border_color(t.accent_edge)
            .child(
                div()
                    .text_heading()
                    .font_semibold()
                    .child(kit::dotted(bardo.text_with(
                        Text::counted(
                            chosen.len(),
                            Text::RenderConfirmTitleOne,
                            Text::RenderConfirmTitle,
                        ),
                        &[("n", &chosen.len().to_string())],
                    ))),
            )
            .child(
                div()
                    .text_body()
                    .text_color(t.text2)
                    .child(tr(bardo, Text::RenderConfirmBody)),
            )
            .when(warnings > 0, |card| {
                card.child(kit::notice(
                    Tone::Warning,
                    bardo.text_with(
                        Text::counted(
                            warnings,
                            Text::RenderConfirmWarningsOne,
                            Text::RenderConfirmWarnings,
                        ),
                        &[("n", &warnings.to_string())],
                    ),
                    cx,
                ))
            })
            .child(
                kit::buttons()
                    .justify_end()
                    .child(
                        kit::button(
                            "render-confirm-back",
                            tr(bardo, Text::RenderConfirmBack),
                            kit::Rank::Quiet,
                        )
                        .debug_selector(|| "render-confirm-back".into())
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.confirm_render = false;
                                this.render_back.set(true);
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        kit::button(
                            "render-confirm",
                            tr(bardo, Text::RenderConfirm),
                            kit::Lead::Decision,
                        )
                        .debug_selector(|| "render-confirm".into())
                        .taking_focus(&self.render_answer)
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                this.start_render(window, cx);
                            },
                        )),
                    ),
            )
            .into_any_element()
    }

    /// Whether the user can choose `target` now: checked, nothing blocks
    /// it, and no render is running.
    fn can_choose(review: &RenderReview, target: &RenderTarget, job: Option<&Job>) -> bool {
        review.is_checked() && target.can_render() && !is_running(job)
    }

    fn include_box(
        &self,
        id: impl Into<gpui_kit::ElementId>,
        target: &RenderTarget,
        ticked: bool,
        cx: &mut Context<Self>,
    ) -> Checkbox {
        let screen = cx.entity().downgrade();
        let account = target.account;
        let bardo = self.bardo.read(cx);
        let name = format!(
            "{} · {}",
            bardo.text(Text::NetworkName(target.network)),
            handle_or_file(bardo, target)
        );
        kit::checkbox_alone(id, name, ticked).on_click(move |checked: &bool, _, cx| {
            let include = *checked;
            let _ = screen.update(cx, |this, cx| this.toggle_target(account, include, cx));
        })
    }

    /// Every target as a row: the network and handle, the preset, the
    /// state of its checks and of its last file.
    fn render_targets(
        &self,
        review: &RenderReview,
        job: Option<&Job>,
        cx: &mut Context<Self>,
    ) -> Collection {
        let shown = self.shown_target(review).map(|target| target.account);
        let mut collection = Collection::new(CollectionKind::List, "render-targets");
        let mut tiles = Vec::new();
        let chosen = self.chosen_targets();
        for target in &review.targets {
            let account = target.account;
            let ticked = chosen.contains(&account);
            let include = Self::can_choose(review, target, job)
                .then(|| self.include_box(("render-include", tiles.len()), target, ticked, cx));
            let bardo = self.bardo.read(cx);
            let unseen = target.last.as_ref().is_some_and(|last| {
                let file = UnseenThing::render(last.id);
                self.run_ahead.read(cx).unseen().is_unseen(file)
            });
            let state = target_state(review, target);
            let mut tile = Tile::new(
                ("render-target", tiles.len()),
                Rc::new(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.selected_target = Some(account);
                    this.fill_render_settings(false, window, cx);
                    cx.notify();
                })),
            );
            tile.selected = shown == Some(account);
            tile.title = Some(tr(bardo, Text::NetworkName(target.network)));
            tile.text = Some(SharedString::from(format!(
                "{} · {}",
                handle_or_file(bardo, target),
                bardo.preset_summary(&target.preset)
            )));
            tile.time = Some(tr(bardo, last_state(target)));
            tile.status = Some(state_chip(bardo, state, cx));
            // With what its file says: beside the box it would read as the
            // box's label.
            tile.unseen = unseen.then(|| tr(bardo, Text::UnseenLabel));
            tile.marks = include
                .map(IntoElement::into_any_element)
                .into_iter()
                .collect();
            tile.attention = matches!(state, TargetState::Warnings(_));
            // A file that went is why the box is ticked (#962).
            tile.time_warns = target.file_gone;
            tile.attention |= target.file_gone;
            tile.failed = state == TargetState::Blocked;
            tiles.push(tile);
        }
        let bardo = self.bardo.read(cx);
        collection.controls = vec![
            div()
                .text_caption()
                .font_semibold()
                .text_color(look(cx).tokens.text2)
                .child(tr(bardo, Text::RenderTargets))
                .into_any_element(),
        ];
        collection.tiles = tiles;
        collection.empty = Some(empties::page(
            EmptyState::new(Lucide::Clapperboard, tr(bardo, Text::RenderNoAccounts)),
            cx,
        ));
        collection.open_by_key(&self.target_keys, self.bardo.read(cx));
        let open = self
            .shown_target(review)
            .filter(|target| Self::can_choose(review, target, job));
        let tick = open.map(|target| {
            let (screen, account) = (cx.entity().downgrade(), target.account);
            let include = !chosen.contains(&account);
            Rc::new(move |_: &mut Window, cx: &mut App| {
                let _ = screen.update(cx, |this, cx| this.toggle_target(account, include, cx));
            }) as OnKey
        });
        collection.tick_by_key(tick, self.bardo.read(cx));
        collection
    }

    /// The picked target: whether it renders, its preset, encoder and
    /// checks, and its last file.
    fn target_inspector(
        &self,
        review: &RenderReview,
        target: &RenderTarget,
        job: Option<&Job>,
        cx: &mut Context<Self>,
    ) -> Inspector {
        let video = self.stage_video(target.preset.aspect, None, cx);
        // The box is the list's: the heading says how it stands.
        let included = Self::can_choose(review, target, job)
            && self.chosen_targets().contains(&target.account);
        let settings = self.render_settings_section(target, job, cx);
        let unseen = target.last.as_ref().and_then(|last| {
            let id = last.id;
            self.run_ahead
                .update(cx, |panel, cx| panel.render_unseen_mark(id, cx))
        });
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let state = target_state(review, target);
        // Until it is looked at, its last file comes before the settings.
        let to_look_at = unseen.is_some();
        let title = h_flex()
            .flex_wrap()
            .gap_x_2()
            .gap_y_1()
            .items_center()
            .child(
                div()
                    .min_w_0()
                    .text_heading()
                    .font_semibold()
                    .child(SharedString::from(format!(
                        "{} · {}",
                        bardo.text(Text::NetworkName(target.network)),
                        handle_or_file(bardo, target)
                    ))),
            )
            .child(state_chip(bardo, state, cx))
            .when(included, |row| row.child(super::included_chip(bardo, cx)))
            .children(unseen)
            .into_any_element();

        let section = |label: Text, body: Vec<AnyElement>| {
            v_flex()
                .gap_1()
                .child(field_label(tr(bardo, label)))
                .children(body)
                .into_any_element()
        };
        let text = |value: String| {
            div()
                .text_body()
                .child(SharedString::from(value))
                .into_any_element()
        };

        let mut body: Vec<AnyElement> = Vec::new();
        if target.file_only {
            let why = if review.loose {
                Text::LooseExportOnly
            } else if !target.network.signs_in() {
                // An account there would upload nothing.
                Text::RenderNoUpload
            } else {
                Text::RenderFileOnly
            };
            let network = bardo.text(Text::NetworkName(target.network));
            let says = bardo.text_with(why, &[("network", &network)]);
            body.push(kit::said_as(Tone::Info, why, says, bardo, cx).into_any_element());
        }
        // What the file will be, beside the video it is of.
        let facts_from = body.len();
        body.push(section(
            Text::RenderColumnPreset,
            vec![
                kit::well(cx)
                    .child(SharedString::from(bardo.preset_summary(&target.preset)))
                    .into_any_element(),
            ],
        ));
        let encoder = match (review.is_checked(), target.encoder) {
            (false, _) => bardo.text(Text::RenderStateChecking).into_owned(),
            (true, Some(encoder)) => bardo.encoder_text(encoder),
            (true, None) => "—".to_owned(),
        };
        body.push(section(Text::RenderEncoder, vec![text(encoder)]));
        if target.bare {
            body.push(
                kit::notice(Tone::Info, tr(bardo, Text::TouchesTikTok), cx).into_any_element(),
            );
        }
        // The credits card the file ends on (#442), counted in its length.
        if let Some(card) = &target.card {
            body.push(
                kit::notice(
                    Tone::Info,
                    bardo.text_with(
                        Text::RenderCardNote,
                        &[("seconds", &card.length.as_secs().to_string())],
                    ),
                    cx,
                )
                .into_any_element(),
            );
        }
        if review.is_checked() {
            let checks = if target.gates.is_empty() {
                vec![
                    kit::chip(Tone::Success, tr(bardo, Text::RenderStateReady), cx)
                        .into_any_element(),
                ]
            } else {
                target
                    .gates
                    .iter()
                    .map(|gate| gate_line(bardo, gate, cx))
                    .collect()
            };
            body.push(
                kit::anchor_in(
                    TourAnchor::Control(Control::RenderChecks),
                    section(Text::RenderColumnChecks, checks),
                    Some(&self.page_scroll),
                )
                .into_any_element(),
            );
        }

        let facts: Vec<AnyElement> = body.drain(facts_from..).collect();
        body.push(super::stage_video::beside(
            video,
            super::stage_video::FACTS,
            facts,
        ));

        let settings = kit::anchor_in(
            TourAnchor::Control(Control::RenderSettings),
            settings,
            Some(&self.page_scroll),
        )
        .into_any_element();

        let mut last = vec![
            h_flex()
                .child(match (&target.last, target.last_current) {
                    (None, _) => kit::chip(Tone::Neutral, tr(bardo, Text::RenderLastNone), cx),
                    // As in its row: the next render makes it again.
                    (Some(_), _) if target.file_gone => {
                        kit::chip(Tone::Warning, tr(bardo, Text::RenderLastGone), cx)
                    }
                    (Some(_), true) => {
                        kit::chip(Tone::Success, tr(bardo, Text::RenderLastCurrent), cx)
                    }
                    (Some(_), false) => {
                        kit::chip(Tone::Warning, tr(bardo, Text::RenderLastOutdated), cx)
                    }
                })
                .into_any_element(),
        ];
        // What the state means, under it (#558).
        if target.last.is_some() && !target.last_current {
            last.push(
                guide::note(
                    bardo,
                    "render-outdated-more",
                    tr(
                        bardo,
                        if target.file_gone {
                            Text::RenderLastGoneHint
                        } else if target.basis_changed {
                            Text::RenderBasisChanged
                        } else {
                            Text::RenderLastOutdatedHint
                        },
                    ),
                    guide::refs::RENDER_LAST,
                    cx,
                )
                .into_any_element(),
            );
        }
        let mut footer = None;
        if let Some(render) = &target.last {
            let on_target = render.loudness_on_target().map(|on_target| {
                if on_target {
                    kit::chip(Tone::Success, tr(bardo, Text::RenderLoudnessOnTarget), cx)
                } else {
                    kit::chip(Tone::Warning, tr(bardo, Text::RenderLoudnessOffTarget), cx)
                }
            });
            last.push(
                h_flex()
                    .gap_2()
                    .items_center()
                    .flex_wrap()
                    .child(
                        div()
                            .min_w_0()
                            .text_body()
                            .text_color(t.text2)
                            .child(SharedString::from(bardo.render_file_line(render))),
                    )
                    .children(on_target)
                    .into_any_element(),
            );
            // What only the render could tell: the rest was among the checks.
            last.extend(
                (render.warnings.iter())
                    .filter(|warning| warning.known_once_rendered())
                    .map(|warning| gate_line(bardo, warning, cx)),
            );
            let path = bardo.render_path(render);
            if path.exists() {
                let reveal = path.clone();
                last.push(
                    h_flex()
                        .child(
                            kit::button(
                                "render-show-file",
                                tr(bardo, Text::RenderShowFile),
                                kit::Rank::Secondary,
                            )
                            .on_click(move |_, _, cx| cx.reveal_path(&reveal)),
                        )
                        .into_any_element(),
                );
            }
            footer = Some(
                kit::details(
                    "render-file-details",
                    tr(bardo, Text::Details),
                    vec![
                        SharedString::from(path.display().to_string()),
                        SharedString::from(render.encoder.clone()),
                    ],
                )
                .into_any_element(),
            );
        }
        let last = kit::anchor_in(
            TourAnchor::Control(Control::RenderLast),
            section(Text::RenderColumnLast, last),
            Some(&self.page_scroll),
        )
        .into_any_element();
        body.extend(if to_look_at {
            [last, settings]
        } else {
            [settings, last]
        });

        let mut inspector = Inspector::new(body);
        inspector.title = Some(title);
        inspector.footer = footer;
        inspector.scroll = Some(self.page_scroll.clone());
        inspector
    }
}

/// Where a target's last file stands.
fn last_state(target: &RenderTarget) -> Text {
    match (&target.last, target.last_current) {
        (None, _) => Text::RenderLastNone,
        (Some(_), _) if target.file_gone => Text::RenderLastGone,
        (Some(_), true) => Text::RenderLastCurrent,
        (Some(_), false) => Text::RenderLastOutdated,
    }
}

/// The account's handle; a network no account stands behind (#341,
/// #360) says *File*.
fn handle_or_file(bardo: &Bardo, target: &RenderTarget) -> String {
    if target.file_only {
        bardo.text(Text::LooseFileTarget).into_owned()
    } else {
        target.handle.clone()
    }
}

/// One choice of a render setting as a row of small buttons, *Default
/// (value)* first; the picked one is filled.
fn choice_row<T: Copy + PartialEq + 'static>(
    id: &'static str,
    options: Vec<(Option<T>, SharedString)>,
    picked: Option<T>,
    enabled: bool,
    pick: impl Fn(&mut ProjectsScreen, Option<T>) + Clone + 'static,
    cx: &mut Context<ProjectsScreen>,
) -> AnyElement {
    let (values, names): (Vec<_>, Vec<_>) = options.into_iter().unzip();
    kit::choices(
        id,
        names
            .into_iter()
            .map(|name| kit::Segment::from(name).disabled(!enabled)),
        values.iter().position(|value| *value == picked),
        cx.listener(move |this, picked: &usize, _, cx| {
            if let Some(value) = values.get(*picked) {
                pick(this, *value);
                this.render_settings_errors.clear();
                this.render_settings_saved = false;
                cx.notify();
            }
        }),
        cx,
    )
    .into_any_element()
}

/// A setting's choices: *Default (value)*, then each value.
fn options<T: Copy>(
    default: SharedString,
    all: &[T],
    label: impl Fn(T) -> SharedString,
) -> Vec<(Option<T>, SharedString)> {
    std::iter::once((None, default))
        .chain(all.iter().map(|&value| (Some(value), label(value))))
        .collect()
}

/// The text a settings box holds or shows: the interface language's
/// decimals for bitrate and loudness.
fn settings_texts(bardo: &Bardo, draft: &RenderSettingsDraft) -> [String; 3] {
    [
        bardo.localized_decimal(&draft.bitrate),
        draft.max_duration.clone(),
        bardo.localized_decimal(&draft.loudness),
    ]
}

impl ProjectsScreen {
    fn render_settings_inputs(&self) -> [&Entity<InputState>; 3] {
        [
            &self.render_bitrate,
            &self.render_max_duration,
            &self.render_loudness,
        ]
    }

    /// Fills this video's settings boxes from the shown target, when they
    /// hold another network's (or always, with `again`): its own values,
    /// and its default preset as each box's placeholder.
    pub(super) fn fill_render_settings(
        &mut self,
        again: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self
            .render_review
            .as_ref()
            .and_then(|review| self.shown_target(review))
        else {
            self.render_draft = None;
            return;
        };
        let network = target.network;
        if !again
            && self
                .render_draft
                .as_ref()
                .is_some_and(|(shown, _)| *shown == network)
        {
            return;
        }
        let draft = RenderSettingsDraft::from(&target.settings);
        let defaults = &target.default_preset;
        let bardo = self.bardo.read(cx);
        let values = settings_texts(bardo, &draft);
        let placeholders = [
            bardo.localized_decimal(&defaults.bitrate.to_string()),
            defaults.max_duration.to_string(),
            bardo.localized_decimal(&defaults.loudness.to_string()),
        ];
        let inputs = self.render_settings_inputs().map(Entity::clone);
        for ((input, value), placeholder) in inputs.iter().zip(values).zip(placeholders) {
            input.update(cx, |input, cx| {
                input.set_value(value, window, cx);
                input.set_placeholder(placeholder, window, cx);
            });
        }
        self.render_draft = Some((network, draft));
        self.render_settings_errors.clear();
        self.render_settings_saved = false;
    }

    /// What the boxes and buttons hold now.
    fn render_settings_draft(
        &self,
        cx: &App,
    ) -> Option<(bardo_app::bardo_domain::Network, RenderSettingsDraft)> {
        let (network, draft) = self.render_draft.as_ref()?;
        let [bitrate, max_duration, loudness] = self
            .render_settings_inputs()
            .map(|input| input.read(cx).value().to_string());
        Some((
            *network,
            RenderSettingsDraft {
                bitrate,
                max_duration,
                loudness,
                ..draft.clone()
            },
        ))
    }

    /// Saves this video's settings for the shown network (or clears them,
    /// with `restore`), then reads the review again.
    pub(super) fn save_render_settings(
        &mut self,
        restore: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(project), Some((network, draft))) =
            (self.project, self.render_settings_draft(cx))
        else {
            return;
        };
        let settings = if restore {
            PresetOverrides::default()
        } else {
            match draft.validate() {
                Ok(settings) => settings,
                Err(errors) => {
                    self.render_settings_errors = errors;
                    cx.notify();
                    return;
                }
            }
        };
        let saved = self
            .bardo
            .read(cx)
            .set_render_settings(project, network, &settings);
        // This network's files are out of date now, so the review chooses
        // them again; what was ticked or left out of the others stays.
        let changed: Vec<_> = (self.render_review.iter())
            .flat_map(|review| &review.targets)
            .filter(|target| target.network == network)
            .map(|target| target.account)
            .collect();
        self.render_choices
            .retain(|(account, _)| !changed.contains(account));
        self.confirm_render = false;
        match saved {
            Ok(()) => self.render_error = None,
            Err(ref error) => self.render_error = Some(error.message()),
        }
        self.load(window, cx);
        self.fill_render_settings(true, window, cx);
        self.render_settings_saved = saved.is_ok() && !restore;
        cx.notify();
    }

    /// The shown target's settings for this video (#360): frame, size and
    /// codec as buttons, bitrate, length limit and loudness as boxes, each
    /// defaulting to the account's or the network's value.
    fn render_settings_section(
        &self,
        target: &RenderTarget,
        job: Option<&Job>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let editable = !is_running(job);
        let draft = self
            .render_draft
            .as_ref()
            .filter(|(network, _)| *network == target.network)
            .map(|(_, draft)| draft.clone())
            .unwrap_or_else(|| RenderSettingsDraft::from(&target.settings));
        let defaults = target.default_preset;
        let (bitrate, max_duration, loudness) = (
            self.render_bitrate.clone(),
            self.render_max_duration.clone(),
            self.render_loudness.clone(),
        );
        let changed = self
            .render_settings_draft(cx)
            .and_then(|(_, now)| now.validate().ok())
            .is_none_or(|now| now != target.settings);
        let default = |value: String| {
            SharedString::from(
                self.bardo
                    .read(cx)
                    .text_with(Text::RenderSettingsDefault, &[("value", &value)]),
            )
        };
        let (aspect_default, resolution_default, codec_default) = (
            default(defaults.aspect.code().to_owned()),
            default(defaults.resolution.to_string()),
            default(defaults.codec.name().to_owned()),
        );
        let aspects = choice_row(
            "render-setting-aspect",
            options(aspect_default, &AspectRatio::ALL, |aspect| {
                SharedString::from(aspect.code())
            }),
            draft.aspect,
            editable,
            |this, value| {
                if let Some((_, draft)) = this.render_draft.as_mut() {
                    draft.aspect = value;
                }
            },
            cx,
        );
        let resolutions = choice_row(
            "render-setting-resolution",
            options(resolution_default, &Resolution::ALL, |resolution| {
                SharedString::from(resolution.to_string())
            }),
            draft.resolution,
            editable,
            |this, value| {
                if let Some((_, draft)) = this.render_draft.as_mut() {
                    draft.resolution = value;
                }
            },
            cx,
        );
        let codecs = choice_row(
            "render-setting-codec",
            options(codec_default, &VideoCodec::ALL, |codec| {
                SharedString::from(codec.name())
            }),
            draft.codec,
            editable,
            |this, value| {
                if let Some((_, draft)) = this.render_draft.as_mut() {
                    draft.codec = value;
                }
            },
            cx,
        );
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let error_for = |error: NetworkAccountFieldError| {
            self.render_settings_errors.contains(&error).then(|| {
                div()
                    .text_caption()
                    .text_color(t.danger)
                    .child(tr(bardo, Text::NetworkAccountFieldError(error)))
            })
        };
        let field = |label: Text, control: AnyElement| {
            v_flex()
                .gap_1()
                .child(
                    div()
                        .text_caption()
                        .text_color(t.text2)
                        .child(tr(bardo, label)),
                )
                .child(kit::with_label(tr(bardo, label), control))
        };
        let input_field = |label: Text, input: &Entity<InputState>, error| {
            field(
                label,
                kit::input(input).disabled(!editable).into_any_element(),
            )
            .children(error_for(error))
        };
        let restorable = !target.settings.is_empty();
        let actions = h_flex()
            .gap_2()
            .flex_wrap()
            .items_center()
            .child(
                kit::button(
                    "render-settings-save",
                    tr(bardo, Text::RenderSettingsSave),
                    kit::lead_if(!(!editable || !changed), kit::Lead::Decision),
                )
                .disabled(!editable || !changed)
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.save_render_settings(false, window, cx);
                })),
            )
            .child(
                kit::button(
                    "render-settings-restore",
                    tr(bardo, Text::RenderSettingsRestore),
                    kit::Rank::Quiet,
                )
                .disabled(!editable || !restorable)
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.save_render_settings(true, window, cx);
                })),
            );
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(field_label(tr(bardo, Text::RenderSettingsTitle))),
            )
            .child(field(Text::RenderPresetAspect, aspects))
            .child(field(Text::RenderPresetResolution, resolutions))
            .child(field(Text::RenderPresetCodec, codecs))
            .child(input_field(
                Text::RenderPresetBitrate,
                &bitrate,
                NetworkAccountFieldError::BitrateInvalid,
            ))
            .child(
                input_field(
                    Text::RenderPresetMaxDuration,
                    &max_duration,
                    NetworkAccountFieldError::MaxDurationInvalid,
                )
                .child(
                    div()
                        .text_caption()
                        .text_color(t.text2)
                        .child(tr(bardo, Text::RenderPresetMaxDurationHint)),
                ),
            )
            .child(input_field(
                Text::RenderPresetLoudness,
                &loudness,
                NetworkAccountFieldError::LoudnessInvalid,
            ))
            .when(self.render_settings_saved, |section| {
                section.child(kit::notice(
                    Tone::Success,
                    tr(bardo, Text::RenderSettingsSaved),
                    cx,
                ))
            })
            .child(actions)
            .into_any_element()
    }
}
