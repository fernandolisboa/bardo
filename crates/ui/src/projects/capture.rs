//! Captures (#189): importing a recording of the user reading the script
//! on camera from the Narration stage, and the Capture stage that shows
//! its takes. The file is read off the UI thread before anything is paid;
//! the import card asks whose voice the speech takes and for the user's
//! word that the recording shows only them. The takes and their cuts come
//! from `bardo_app`; this view lays them out the same in every style.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bardo_app::bardo_domain::{
    AnalysisPart, ApprovalBlock, BoundaryMove, BudgetLevel, Capture, CaptureVoice, ClipModelRef,
    Device, Job, JobFailureKind, JobState, LookFace, Money, Narration, Preflight, PreflightCheck,
    PreflightOutcome, Provider, Said, SetSource, Take, TakeChecks, TakeFlag, TakeMode, TakeResult,
    TakeSet, TakeSpend, TakeStep, TypedText, VideoProjectId,
};
use bardo_app::{
    AnalysisStatus, Bardo, BudgetConsent, CaptureError, CaptureVoiceChoice, ChosenCapture, Control,
    ControlPlayer, ControlStatus, ControlVideoView, NarrationView, PerformedStep,
    PerformedTakeView, PerformedView, PicturesConsent, SetChoice, SetPicture, SetScene,
    SpendEstimate, Stage, TakeAnalysisView, TakePart, TakeStand, TestStand, Text, TourAnchor,
    making_held, take_moment, take_source,
};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, ImageSource, ObjectFit, PathPromptOptions, Pixels,
    RenderImage, SharedString, Task, Window, div, img,
};

use super::narration_ask::{NarrationAsk, NarrationWay};
use super::{EditorAt, ProjectsScreen, clock};
use crate::appearance::look;
use crate::guide;
use crate::kit::{self, Tone};
use crate::kit::{TextRoles as _, Tipped as _};
use crate::parts::Fact;
use crate::shell::tr;
use crate::spend::{budget_question, cap_line, over_line, unknown_lines, usual_price};

/// Importing a capture: the file being chosen or read, the one read with
/// what it would cost, and the user's answers on its card.
pub(super) struct CaptureImport {
    /// Choosing or reading a file; dropping it stops waiting.
    pub(super) choosing: Option<Task<()>>,
    pub(super) reading: bool,
    pub(super) chosen: Option<(ChosenCapture, SpendEstimate)>,
    pub(super) voice: CaptureVoiceChoice,
    /// Whether the user ticked that the recording shows only them.
    pub(super) confirmed: bool,
    /// An import held back at a budget.
    pub(super) ask: Option<NarrationAsk>,
    /// What the Capture stage says went wrong.
    pub(super) error: Option<Text>,
    /// Whether Remove capture waits for the user to confirm it.
    pub(super) confirm_remove: bool,
    /// A take's control video being watched.
    pub(super) watching: Option<Watching>,
    /// The take whose scene images are offered as its set, with them.
    pub(super) scene_picker: Option<(usize, Vec<SetScene>)>,
    /// Choosing a set picture; dropping it stops waiting.
    pub(super) choosing_set: Option<Task<()>>,
    /// The take whose prompt is open in the editor.
    pub(super) editing_prompt: Option<usize>,
    /// A take's paid step held back at a budget or the video's cap.
    pub(super) performed_ask: Option<(usize, PerformedStep, PerformedAsk)>,
    /// Whether the cap per video is open for editing.
    pub(super) editing_cap: bool,
    /// What saving the cap said: saved, or why not.
    pub(super) cap_note: Option<(Tone, Text)>,
    /// The take whose final was just added to the media.
    pub(super) used: Option<usize>,
    /// The take a mark of the recording led to.
    pub(super) went_to: Option<kit::Picked<usize>>,
    /// Where the recording's player is drawn: going to a take keeps it in
    /// sight.
    pub(super) player_at: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Whether an approved test take is open to be seen again.
    pub(super) test_shown: bool,
    /// The takes whose parts that are done show again.
    pub(super) steps_open: Vec<usize>,
    /// The recording, for the pictures of its takes; `None` once it is gone.
    pub(super) frames_of: Option<PathBuf>,
}

/// Why a paid take waits for the user: a provider's monthly budget, with
/// what it would cost, or the video's cap, with the spend it would reach.
pub(super) enum PerformedAsk {
    Budget(SpendEstimate),
    /// Over the cap, with the take's estimate and any budget it reaches.
    Cap(TakeSpend, SpendEstimate),
}

/// A take's control video, or its draft, final or test, in its player,
/// with the picture showing.
pub(super) struct Watching {
    pub(super) take: usize,
    /// `None` for the control video.
    pub(super) step: Option<TakeStep>,
    pub(super) player: ControlPlayer,
    pub(super) frame: Option<Arc<RenderImage>>,
}

impl Default for CaptureImport {
    fn default() -> Self {
        Self {
            choosing: None,
            reading: false,
            chosen: None,
            voice: CaptureVoiceChoice::Persona,
            confirmed: false,
            ask: None,
            error: None,
            confirm_remove: false,
            watching: None,
            scene_picker: None,
            choosing_set: None,
            editing_prompt: None,
            performed_ask: None,
            editing_cap: false,
            cap_note: None,
            used: None,
            went_to: None,
            player_at: Rc::default(),
            test_shown: false,
            steps_open: Vec::new(),
            frames_of: None,
        }
    }
}

/// How high the picture of a take is, wide and upright, in px at 100%.
const FRAME: f32 = 72.;
const FRAME_UPRIGHT: f32 = 128.;
/// A player rounds a moment to a picture's: this far before a take it is
/// at the take.
const NEARLY: Duration = Duration::from_millis(50);

/// Where a take stands, and whether its next step is the screen's.
#[derive(Clone, Copy)]
struct Turn {
    stand: TakeStand,
    leads: bool,
}

impl Turn {
    /// How the button of the step a take at `stand` waits for is drawn:
    /// above the take's others while that is where it stands.
    fn asked(self, stand: TakeStand) -> kit::Asked {
        if self.stand == stand {
            kit::lead_if(self.leads, kit::Lead::NextStep)
        } else {
            kit::Rank::Quiet.into()
        }
    }
}

/// What a take's performed clip shows, part by part.
struct TakeClip {
    model: AnyElement,
    /// `None` while the take cannot have one yet.
    prompt: Option<AnyElement>,
    /// Its draft and final; `None` before there is anything to say of them.
    making: Option<AnyElement>,
}

fn stand_tone(stand: TakeStand) -> Tone {
    match stand {
        TakeStand::Blocked => Tone::Danger,
        stand if stand.is_stuck() => Tone::Warning,
        TakeStand::Used | TakeStand::Ready => Tone::Success,
        TakeStand::Preparing
        | TakeStand::Making
        | TakeStand::ToApprove
        | TakeStand::DraftToReview
        | TakeStand::ToUse => Tone::Info,
        _ => Tone::Neutral,
    }
}

fn test_tone(stand: TestStand) -> Tone {
    match stand {
        TestStand::Approved => Tone::Success,
        TestStand::Making | TestStand::ToReview => Tone::Info,
        TestStand::Stopped => Tone::Warning,
        TestStand::NotNeeded | TestStand::Waits | TestStand::ToMake => Tone::Neutral,
    }
}

/// The prompt of take `index` of a narration that is a capture's.
fn take_prompt(view: &NarrationView, index: usize) -> Option<String> {
    let take = view.performed.as_ref()?.takes.get(index)?;
    take.prompt.as_ref().map(|prompt| prompt.text.clone())
}

/// What the video's performed takes cost so far and still need, against
/// its cap.
fn spend_line(bardo: &Bardo, spend: &TakeSpend) -> SharedString {
    SharedString::from(bardo.text_with(
        Text::TakeSpendLine,
        &[
            ("spent", &bardo.money(spend.spent)),
            ("to_come", &bardo.money(spend.to_come)),
            ("total", &bardo.money(spend.projected())),
            ("cap", &bardo.money(spend.cap)),
        ],
    ))
}

/// A stable name for a paid step, for element ids.
fn step_code(step: PerformedStep) -> &'static str {
    match step {
        PerformedStep::Prompt => "prompt",
        PerformedStep::Make(step) => step.code(),
    }
}

/// `40 s`, `3 min`: about how long an analysis has left.
fn rough(left: Duration) -> String {
    let seconds = left.as_secs();
    if seconds < 90 {
        format!("{} s", seconds.max(1))
    } else {
        format!("{} min", seconds.div_ceil(60))
    }
}

/// Whether an analysis runs or ran on the processor.
fn on_cpu(status: &AnalysisStatus) -> bool {
    matches!(
        status,
        AnalysisStatus::Running {
            gpu: Some(false),
            ..
        } | AnalysisStatus::Done {
            device: Device::Cpu { .. }
        }
    )
}

/// How much longer or shorter than its take a draft or final is, when
/// the difference shows.
fn length_note(bardo: &Bardo, made: Duration, take: Duration) -> Option<String> {
    let difference = made.abs_diff(take);
    if difference < Duration::from_millis(500) {
        return None;
    }
    let text = if made > take {
        Text::TakeLonger
    } else {
        Text::TakeShorter
    };
    Some(bardo.text_with(text, &[("seconds", &bardo.seconds(difference))]))
}

/// A player's picture, upright or wide at most 180 px high, and what
/// stopped it playing.
fn render_player(bardo: &Bardo, watching: &Watching, muted: gpui_kit::Hsla) -> AnyElement {
    let size = watching.player.size();
    let height = 180.0_f32;
    let width = height * size.width as f32 / size.height.max(1) as f32;
    let picture = div()
        .w(kit::scaled(width))
        .h(kit::scaled(height))
        .max_w_full()
        .bg(gpui_kit::black())
        .rounded_md()
        .overflow_hidden()
        .when_some(watching.frame.clone(), |frame, image| {
            frame.child(
                img(ImageSource::Render(image))
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            )
        });
    v_flex()
        .gap_1()
        .child(picture)
        .when_some(watching.player.error(), |column, error| {
            column.child(
                div()
                    .text_caption()
                    .text_color(muted)
                    .child(tr(bardo, *error)),
            )
        })
        .into_any_element()
}

/// `1080 × 1920`.
fn picture_size(width: u32, height: u32) -> String {
    format!("{width} × {height}")
}

/// `29.97`, `30`.
fn frame_rate(fps_milli: u32) -> String {
    let fps = format!("{:.2}", f64::from(fps_milli) / 1000.0);
    fps.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl ProjectsScreen {
    /// Asks for a recording, then reads it in the background to show what
    /// it holds and what importing it costs.
    pub(super) fn choose_capture(&mut self, cx: &mut Context<Self>) {
        self.narration_error = None;
        self.capture.ask = None;
        let Some(project) = self.project else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let reader = bardo.capture_reader();
        // The persona's voice when the project has one that can take it.
        let voice = if bardo.capture_persona(project).is_ok() {
            CaptureVoiceChoice::Persona
        } else {
            CaptureVoiceChoice::Own
        };
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(bardo, Text::CaptureImportDialog)),
        });
        self.capture.choosing = Some(cx.spawn(async move |this, cx| {
            let (path, failed) = match chosen.await {
                Ok(Ok(Some(paths))) => (paths.into_iter().next(), false),
                Ok(Err(_)) => (None, true),
                Ok(Ok(None)) | Err(_) => (None, false),
            };
            let Some(path) = path else {
                let _ = this.update(cx, |this, cx| {
                    this.capture.choosing = None;
                    if failed {
                        this.narration_error = Some(Text::FileDialogFailed);
                    }
                    cx.notify();
                });
                return;
            };
            let _ = this.update(cx, |this, cx| {
                this.capture.reading = true;
                cx.notify();
            });
            let read = cx
                .background_executor()
                .spawn(async move { reader.open(&path) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.capture.choosing = None;
                this.capture.reading = false;
                match read.and_then(|chosen| {
                    let estimate = this
                        .bardo
                        .read(cx)
                        .capture_estimate(project, &chosen, voice)?;
                    Ok((chosen, estimate))
                }) {
                    Ok(chosen) => {
                        this.capture.chosen = Some(chosen);
                        this.capture.voice = voice;
                        this.capture.confirmed = false;
                    }
                    Err(error) => this.narration_error = Some(error.message()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Picks whose voice the speech takes; the estimate follows.
    fn pick_capture_voice(&mut self, voice: CaptureVoiceChoice, cx: &mut Context<Self>) {
        self.capture.voice = voice;
        if let Some(id) = self.project
            && let Some((chosen, estimate)) = self.capture.chosen.as_mut()
        {
            match self.bardo.read(cx).capture_estimate(id, chosen, voice) {
                Ok(new) => *estimate = new,
                Err(error) => self.narration_error = Some(error.message()),
            }
        }
        cx.notify();
    }

    /// Starts importing the chosen capture.
    pub(super) fn import_capture(
        &mut self,
        pictures: PicturesConsent,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.capture.ask = None;
        let (Some(id), Some((chosen, _))) = (self.project, self.capture.chosen.as_ref()) else {
            return;
        };
        if let Some(player) = self.player.as_mut() {
            player.pause();
        }
        match self.bardo.read(cx).import_capture(
            id,
            chosen,
            self.capture.voice,
            self.capture.confirmed,
            pictures,
            consent,
        ) {
            Ok(_) => {
                self.capture.chosen = None;
                self.capture.confirmed = false;
                self.narration_error = None;
            }
            Err(CaptureError::WouldOutdatePictures(stake)) => {
                self.capture.ask = Some(NarrationAsk::Pictures(stake));
            }
            Err(CaptureError::OverBudget(estimate)) => {
                self.capture.ask = Some(NarrationAsk::Budget(pictures, estimate));
            }
            Err(error) => self.narration_error = Some(error.message()),
        }
        self.load(window, cx);
        cx.notify();
    }

    pub(super) fn cancel_capture(&mut self, cx: &mut Context<Self>) {
        self.capture.chosen = None;
        self.capture.ask = None;
        self.capture.confirmed = false;
        cx.notify();
    }

    /// Moves the cut after take `index`.
    fn move_cut(
        &mut self,
        index: usize,
        to: BoundaryMove,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        self.capture.confirm_remove = false;
        self.capture.error = self
            .bardo
            .read(cx)
            .move_take_boundary(id, index, to)
            .err()
            .map(|error| error.message());
        self.load(window, cx);
        cx.notify();
    }

    fn set_take_mode(
        &mut self,
        index: usize,
        mode: TakeMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        self.capture.error = self
            .bardo
            .read(cx)
            .set_take_mode(id, index, mode)
            .err()
            .map(|error| error.message());
        self.load(window, cx);
        cx.notify();
    }

    fn analyze_take(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        self.capture.error = self
            .bardo
            .read(cx)
            .analyze_take(id, index)
            .err()
            .map(|error| error.message());
        self.load(window, cx);
        cx.notify();
    }

    fn build_control(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        self.capture.error = self
            .bardo
            .read(cx)
            .build_control_video(id, index)
            .err()
            .map(|error| error.message());
        self.load(window, cx);
        cx.notify();
    }

    fn stop_control(&mut self, job: bardo_app::bardo_domain::JobId, cx: &mut Context<Self>) {
        // A job that already ended has nothing to stop.
        let _ = self.bardo.read(cx).cancel_job(job);
        cx.notify();
    }

    fn approve_control(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        self.capture.error = self
            .bardo
            .read(cx)
            .approve_control_video(id, index)
            .err()
            .map(|error| error.message());
        // Approved, it folds with what is done.
        if self.capture.error.is_none() {
            self.close_control(usize::MAX, window, cx);
        }
        self.load(window, cx);
        cx.notify();
    }

    fn set_take_set(
        &mut self,
        index: usize,
        choice: SetChoice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        self.capture.scene_picker = None;
        self.close_control(index, window, cx);
        self.capture.error = self
            .bardo
            .read(cx)
            .set_take_set(id, index, choice)
            .err()
            .map(|error| error.message());
        self.load(window, cx);
        cx.notify();
    }

    /// Asks for a PNG or JPEG to be take `index`'s set.
    fn choose_set_picture(&mut self, index: usize, cx: &mut Context<Self>) {
        self.capture.scene_picker = None;
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(self.bardo.read(cx), Text::SetImportDialog)),
        });
        self.capture.choosing_set = Some(cx.spawn(async move |this, cx| {
            let (path, failed) = match chosen.await {
                Ok(Ok(Some(paths))) => (paths.into_iter().next(), false),
                Ok(Err(_)) => (None, true),
                Ok(Ok(None)) | Err(_) => (None, false),
            };
            // Read and checked off this thread: it may be large.
            let picture = match path {
                Some(path) => Some(
                    cx.background_executor()
                        .spawn(async move { SetPicture::read(&path) })
                        .await,
                ),
                None => None,
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.capture.choosing_set = None;
                match picture {
                    Some(Ok(picture)) => {
                        this.set_take_set(index, SetChoice::Picture(picture), window, cx)
                    }
                    Some(Err(error)) => this.capture.error = Some(error.message()),
                    None if failed => this.capture.error = Some(Text::FileDialogFailed),
                    None => {}
                }
                cx.notify();
            });
        }));
    }

    /// Plays take `index`'s control video, or stops it.
    fn toggle_control(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        if let Some(watching) = self
            .capture
            .watching
            .as_mut()
            .filter(|watching| watching.take == index && watching.step.is_none())
        {
            watching.player.toggle();
            self.rest_recording();
            cx.notify();
            return;
        }
        self.close_control(usize::MAX, window, cx);
        match self.bardo.read(cx).control_player(id, index) {
            Ok(player) => {
                self.capture.watching = Some(Watching {
                    take: index,
                    step: None,
                    player,
                    frame: None,
                });
            }
            Err(error) => self.capture.error = Some(error.message()),
        }
        self.rest_recording();
        cx.notify();
    }

    /// Plays take `index`'s draft or final with the take's voice, or stops
    /// it.
    fn toggle_take_result(
        &mut self,
        index: usize,
        step: TakeStep,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        if let Some(watching) = self
            .capture
            .watching
            .as_mut()
            .filter(|watching| watching.take == index && watching.step == Some(step))
        {
            watching.player.toggle();
            self.rest_recording();
            cx.notify();
            return;
        }
        self.close_control(usize::MAX, window, cx);
        match self.bardo.read(cx).take_result_player(id, index, step) {
            Ok(player) => {
                self.capture.watching = Some(Watching {
                    take: index,
                    step: Some(step),
                    player,
                    frame: None,
                });
            }
            Err(error) => self.capture.error = Some(error.message()),
        }
        self.rest_recording();
        cx.notify();
    }

    /// Whether a prompt or a performed take of take `index` is being made:
    /// its mode, set, cuts and model stay as they are until it ends.
    fn take_busy(&self, index: usize) -> bool {
        self.narration
            .as_ref()
            .and_then(|view| view.performed.as_ref())
            .and_then(|performed| performed.takes.get(index))
            .is_some_and(|take| take.is_busy())
    }

    /// Runs a performed clip action on the project, showing what went
    /// wrong. `true` when it went through.
    fn performed_action(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        action: impl FnOnce(&Bardo, VideoProjectId) -> Result<(), CaptureError>,
    ) -> bool {
        let Some(id) = self.project else {
            return false;
        };
        self.capture.confirm_remove = false;
        self.capture.used = None;
        self.capture.performed_ask = None;
        self.capture.cap_note = None;
        let result = action(self.bardo.read(cx), id);
        let done = result.is_ok();
        self.capture.error = result.err().map(|error| error.message());
        self.load(window, cx);
        cx.notify();
        done
    }

    /// Makes take `index` go to `model`, or to the channel's with `None`.
    fn set_take_model(
        &mut self,
        index: usize,
        model: Option<ClipModelRef>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Another model takes another prompt: what was typed for this one is
        // kept until the user drops it (#953).
        if self.capture.editing_prompt == Some(index) {
            self.keep_unsaved(cx);
            self.capture.editing_prompt = None;
        }
        self.performed_action(window, cx, |bardo, id| {
            bardo.set_take_model(id, index, model)
        });
    }

    /// Writes take `index`'s prompt or makes its test, draft or final,
    /// asking first past a budget or the video's cap.
    fn performed_step(
        &mut self,
        index: usize,
        step: PerformedStep,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.capture.performed_ask = None;
        let mut ask = None;
        self.performed_action(window, cx, |bardo, id| {
            let started = match step {
                PerformedStep::Prompt => bardo.write_take_prompt(id, index, consent),
                PerformedStep::Make(made) => bardo.make_performed_take(id, index, made, consent),
            };
            match started {
                Ok(_) => Ok(()),
                Err(CaptureError::OverBudget(estimate)) => {
                    ask = Some(PerformedAsk::Budget(estimate));
                    Ok(())
                }
                Err(CaptureError::OverCap(spend, estimate)) => {
                    ask = Some(PerformedAsk::Cap(spend, estimate));
                    Ok(())
                }
                Err(error) => Err(error),
            }
        });
        if let Some(ask) = ask {
            self.capture.performed_ask = Some((index, step, ask));
        }
    }

    /// The prompt of take `index` as saved.
    pub(super) fn take_prompt(&self, index: usize) -> Option<String> {
        take_prompt(self.narration.as_ref()?, index)
    }

    /// The take whose prompt is open, and its prompt as saved.
    pub(super) fn take_edited(&self) -> Option<(TypedText, String)> {
        let index = self.capture.editing_prompt?;
        Some((self.take_field(index)?, self.take_prompt(index)?))
    }

    pub(super) fn take_field(&self, index: usize) -> Option<TypedText> {
        let capture = self.narration.as_ref()?.capture.as_ref()?;
        let said = Said::of(&self.take_prompt(index)?);
        Some(TypedText::Take(capture.id, index, said))
    }

    /// The narration is about to be `now`: an open prompt that went (a new
    /// build or model) or was written again has no editor left, and what
    /// was typed in it waits apart.
    pub(super) fn leave_take_prompt(&mut self, now: &NarrationView, cx: &App) {
        let Some(index) = self.capture.editing_prompt else {
            return;
        };
        let capture = |view: &NarrationView| view.capture.as_ref().map(|capture| capture.id);
        let was = self.narration.as_ref().and_then(capture);
        let prompt = take_prompt(now, index);
        if prompt.is_none() || capture(now) != was || prompt != self.take_prompt(index) {
            self.keep_unsaved(cx);
            self.capture.editing_prompt = None;
        }
    }

    /// Opens take `index`'s prompt in the editor.
    pub(super) fn edit_take_prompt(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(field), Some(saved)) = (self.take_field(index), self.take_prompt(index)) else {
            return;
        };
        // Another's, being typed, waits for its turn.
        self.keep_unsaved(cx);
        let text = self.text_to_edit(field, saved);
        self.capture.editing_prompt = Some(index);
        self.take_prompt_editor
            .update(cx, |input, cx| input.set_value(text, window, cx));
        cx.notify();
    }

    fn save_take_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.capture.editing_prompt else {
            return;
        };
        let field = self.take_field(index);
        let text = self.take_prompt_editor.read(cx).value().to_string();
        if self.performed_action(window, cx, |bardo, id| {
            bardo.edit_take_prompt(id, index, &text)
        }) {
            self.close_take_prompt(field);
        }
    }

    /// Whether the open editor of a take's prompt holds edits.
    fn take_unsaved(&self, cx: &App) -> bool {
        let typed = self.take_prompt_editor.read(cx).value();
        self.take_edited()
            .is_some_and(|(_, saved)| saved.trim() != typed.trim())
    }

    /// Closes the editor of a prompt saved or left as it was.
    fn close_take_prompt(&mut self, field: Option<TypedText>) {
        self.capture.editing_prompt = None;
        if let Some(field) = field {
            self.settle_text(field);
        }
    }

    /// Checks again on take `index`'s draft or final job that was stopped
    /// or failed after Higgsfield took its request: it polls that request.
    fn check_take_again(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.performed_action(window, cx, |bardo, id| bardo.check_take_again(id, index));
    }

    fn use_performed_take(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        match self.bardo.read(cx).use_performed_take(id, index) {
            Ok(_) => {
                self.capture.error = None;
                self.capture.used = Some(index);
            }
            Err(error) => self.capture.error = Some(error.message()),
        }
        self.load(window, cx);
        cx.notify();
    }

    /// Opens the video's cap for editing, filled with the cap as it is.
    fn edit_take_cap(&mut self, cap: Money, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.bardo.read(cx).amount_typed(cap);
        self.take_cap_input.update(cx, |input, cx| {
            input.set_value(shown, window, cx);
            input.focus(window, cx);
        });
        self.capture.editing_cap = true;
        self.capture.cap_note = None;
        cx.notify();
    }

    /// Saves the cap as typed; nothing typed goes back to the default.
    fn save_take_cap(
        &mut self,
        typed: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let typed = typed.unwrap_or_else(|| self.take_cap_input.read(cx).value().to_string());
        if self.performed_action(window, cx, |bardo, id| bardo.set_take_cap(id, &typed)) {
            self.capture.editing_cap = false;
            self.capture.cap_note = Some((Tone::Success, Text::TakeCapSaved));
        } else {
            self.capture.cap_note = self.capture.error.take().map(|error| (Tone::Danger, error));
        }
    }

    /// Closes the player, unless it is take `keep`'s, freeing its picture.
    pub(super) fn close_control(
        &mut self,
        keep: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .capture
            .watching
            .as_ref()
            .is_some_and(|watching| watching.take != keep)
            && let Some(watching) = self.capture.watching.take()
            && let Some(frame) = watching.frame
        {
            cx.drop_image(frame, Some(window));
        }
    }

    /// Pauses the recording while a take's video plays: one is watched at
    /// a time.
    fn rest_recording(&mut self) {
        let watched = |watching: &Watching| watching.player.is_playing();
        if self.capture.watching.as_ref().is_some_and(watched) {
            self.stage_player.pause();
        }
    }

    /// Pauses the control video player, if one is playing.
    pub(super) fn pause_control(&mut self) {
        if let Some(watching) = self.capture.watching.as_mut() {
            watching.player.stop();
        }
    }

    /// Moves the control video player on and swaps in a new picture when
    /// one is due. A player whose take was built again since, or off the
    /// Capture stage, closes.
    pub(super) fn advance_control(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(watching) = self.capture.watching.as_ref() else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let narration = self.narration.as_ref();
        let path = match watching.step {
            None => narration
                .and_then(|view| view.controls.get(watching.take))
                .and_then(|view| view.built.as_ref())
                .map(|built| bardo.control_video_path(built)),
            Some(step) => narration
                .and_then(|view| view.performed.as_ref())
                .and_then(|performed| match step {
                    TakeStep::Draft => performed
                        .takes
                        .get(watching.take)
                        .and_then(|take| take.draft.as_ref()),
                    TakeStep::Final => performed
                        .takes
                        .get(watching.take)
                        .and_then(|take| take.final_take.as_ref()),
                    TakeStep::Test => performed
                        .test
                        .as_ref()
                        .filter(|test| test.position as usize == watching.take),
                })
                .map(|made| bardo.take_result_path(made)),
        };
        let current = self.current_stage() == Some(Stage::Capture)
            && path.is_some_and(|path| path == watching.player.path());
        if !current {
            self.close_control(usize::MAX, window, cx);
            return;
        }
        let Some(watching) = self.capture.watching.as_mut() else {
            return;
        };
        if !watching.player.needs_ticks() {
            return;
        }
        if let Some(frame) = watching.player.tick(Instant::now()) {
            let size = frame.size;
            // RenderImage holds BGRA in an RGBA-typed buffer; no swizzle.
            if let Some(buffer) = image::RgbaImage::from_raw(size.width, size.height, frame.bgra) {
                let next = Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]));
                if let Some(old) = watching.frame.replace(next) {
                    cx.drop_image(old, Some(window));
                }
            }
        }
        window.request_animation_frame();
    }

    fn remove_capture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        // Its files go: nothing may be reading them.
        self.close_control(usize::MAX, window, cx);
        self.rest_stage_video(window, cx);
        self.capture.error = self
            .bardo
            .read(cx)
            .remove_capture(id)
            .err()
            .map(|error| error.message());
        self.load(window, cx);
        cx.notify();
    }

    /// The Narration stage's button that imports a capture, with its ⓘ.
    pub(super) fn render_capture_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        h_flex()
            .gap_1()
            .items_center()
            .child(
                kit::button(
                    "import-capture",
                    tr(bardo, Text::CaptureImport),
                    kit::Rank::Secondary,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.choose_capture(cx))),
            )
            .child(guide::info(
                bardo,
                "import-capture-info",
                tr(bardo, Text::CaptureImportHint),
                guide::refs::CAPTURE_IMPORT,
            ))
            .into_any_element()
    }

    /// The Narration stage's capture parts below its buttons: the file
    /// being read, the chosen one's card, and the budget question.
    pub(super) fn render_capture_import(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let bardo = self.bardo.read(cx);
        let mut parts = Vec::new();
        if self.capture.reading {
            parts.push(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(Spinner::new().small())
                    .child(div().text_body().child(tr(bardo, Text::RecordingReading)))
                    .into_any_element(),
            );
        }
        if self.capture.ask.is_none()
            && let Some((chosen, estimate)) = &self.capture.chosen
        {
            parts.push(self.render_chosen_capture(chosen, estimate, cx));
        }
        if let Some(ask) = &self.capture.ask {
            parts.push(self.narration_question(NarrationWay::Capture, ask, cx));
        }
        parts
    }

    /// The capture the user chose: what it holds, whose voice its speech
    /// takes, the user's word that it shows only them, the cost, and
    /// whether to go ahead.
    fn render_chosen_capture(
        &self,
        chosen: &ChosenCapture,
        estimate: &SpendEstimate,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let persona = self.project.map(|id| bardo.capture_persona(id));
        let persona_label = match &persona {
            Some(Ok(persona)) => SharedString::from(bardo.text_with(
                Text::CaptureVoicePersona,
                &[
                    ("persona", persona.details.name()),
                    ("voice", persona.details.voice().name()),
                ],
            )),
            _ => tr(bardo, Text::CaptureVoicePersonaNone),
        };
        let persona_problem = match persona {
            Some(Err(error)) => Some(error.message()),
            _ => None,
        };
        let voice = self.capture.voice;
        let voices = [CaptureVoiceChoice::Persona, CaptureVoiceChoice::Own];
        let can_persona = persona_problem.is_none();
        let ready = self.capture.confirmed && (voice == CaptureVoiceChoice::Own || can_persona);
        let video = &chosen.video;
        kit::card(cx)
            .gap_2()
            .p_3()
            .child(div().text_body().child(SharedString::from(bardo.text_with(
                Text::CaptureChosen,
                &[
                    ("file", &chosen.file_name),
                    ("size", &picture_size(video.width, video.height)),
                    ("fps", &frame_rate(video.fps_milli)),
                    ("length", &clock(video.duration)),
                ],
            ))))
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_caption()
                            .font_semibold()
                            .child(tr(bardo, Text::CaptureVoice)),
                    )
                    .child(kit::choices(
                        "capture-voice",
                        [
                            kit::Segment::from(persona_label).disabled(!can_persona),
                            kit::Segment::from(tr(bardo, Text::CaptureVoiceOwn)),
                        ],
                        voices.iter().position(|choice| *choice == voice),
                        cx.listener(move |this, picked: &usize, _, cx| {
                            if let Some(choice) = voices.get(*picked).copied() {
                                this.pick_capture_voice(choice, cx);
                            }
                        }),
                        cx,
                    ))
                    .children(persona_problem.map(|problem| kit::note_said(problem, bardo, cx))),
            )
            .child(
                kit::checkbox(
                    "capture-confirm",
                    tr(bardo, Text::CaptureConfirm),
                    self.capture.confirmed,
                )
                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                    this.capture.confirmed = *checked;
                    cx.notify();
                })),
            )
            .child(
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, Text::CaptureSteps)),
            )
            .when(
                self.narration
                    .as_ref()
                    .is_some_and(|view| view.narration.is_some()),
                |card| {
                    card.child(
                        div()
                            .text_caption()
                            .text_color(theme.muted_foreground)
                            .child(tr(bardo, Text::RecordingReplaces)),
                    )
                },
            )
            .child(
                h_flex().gap_2().flex_wrap().child(
                    kit::paid(
                        "use-capture",
                        tr(bardo, Text::UseCapture),
                        kit::lead_if(ready, kit::Lead::Decision),
                        self.checked_price(estimate, true, cx),
                    )
                    .disabled(!ready)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.import_capture(PicturesConsent::Ask, BudgetConsent::Ask, window, cx)
                    }))
                    .beside(
                        kit::button(
                            "cancel-capture",
                            tr(bardo, Text::CancelRecording),
                            kit::Rank::Quiet,
                        )
                        .on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| this.cancel_capture(cx)),
                        ),
                    ),
                ),
            )
            .into_any_element()
    }

    /// The Capture stage: the recording and its voice, its takes with the
    /// cuts between them, and removing it.
    pub(super) fn capture_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(view) = self.narration.as_ref() else {
            return Vec::new();
        };
        let (Some(capture), Some(narration)) = (view.capture.as_ref(), view.narration.as_ref())
        else {
            return Vec::new();
        };
        // The takes show, whatever else does.
        self.drawn.capture(|_| {});
        let takes = self.render_takes(capture, narration, cx);
        let bardo = self.bardo.read(cx);
        let scroll = Some(&self.page_scroll);
        let tagged = |anchor: TourAnchor, element: AnyElement| {
            kit::anchor_in(anchor, element, scroll).into_any_element()
        };
        let mut page = Vec::new();
        if let Some(error) = self.capture.error {
            page.push(kit::said(Tone::Danger, error, bardo, cx).into_any_element());
        }
        if view.stale {
            page.push(
                kit::notice(Tone::Warning, tr(bardo, Text::CaptureStale), cx).into_any_element(),
            );
        }
        page.push(tagged(
            TourAnchor::Control(Control::CaptureSummary),
            self.render_recording(capture, view.performed.as_ref(), cx),
        ));
        page.push(tagged(TourAnchor::Control(Control::CaptureTakes), takes));
        let removal_held = self
            .narration_running()
            .then(|| tr(bardo, Text::CaptureHeldRunning));
        let remove = if self.capture.confirm_remove {
            kit::card(cx)
                .p_3()
                .gap_2()
                .border_color(look(cx).tokens.accent_edge)
                .child(
                    div()
                        .text_body()
                        .child(tr(bardo, Text::CaptureRemoveConfirm)),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            kit::button(
                                "remove-capture-confirm",
                                tr(bardo, Text::CaptureRemove),
                                kit::Rank::Danger,
                            )
                            .disabled(self.narration_running())
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.remove_capture(window, cx)
                            }))
                            .tip_if("remove-capture-confirm", removal_held.clone()),
                        )
                        .child(
                            kit::button(
                                "remove-capture-keep",
                                tr(bardo, Text::CaptureRemoveKeep),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.capture.confirm_remove = false;
                                    cx.notify();
                                },
                            )),
                        ),
                )
                .into_any_element()
        } else {
            h_flex()
                .gap_1()
                .items_center()
                .child(
                    kit::button(
                        "remove-capture",
                        tr(bardo, Text::CaptureRemove),
                        kit::Rank::Danger,
                    )
                    .disabled(self.narration_running())
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.capture.confirm_remove = true;
                        this.capture.error = None;
                        cx.notify();
                    }))
                    .tip_if("remove-capture", removal_held),
                )
                .child(guide::info(
                    bardo,
                    "remove-capture-info",
                    tr(bardo, Text::CaptureRemoveHint),
                    guide::refs::CAPTURE_REMOVE,
                ))
                .into_any_element()
        };
        page.push(tagged(TourAnchor::Control(Control::CaptureRemove), remove));
        page
    }

    /// Where each take stands, in order.
    fn take_stands(&self) -> Vec<TakeStand> {
        let Some(view) = self.narration.as_ref() else {
            return Vec::new();
        };
        let takes = view.capture.as_ref().map(|capture| &capture.takes);
        let performed = view.performed.as_ref();
        takes
            .map_or(&[][..], |takes| takes.as_slice())
            .iter()
            .enumerate()
            .map(|(index, take)| {
                TakeStand::of(
                    take,
                    view.analyses.get(index),
                    view.controls.get(index),
                    performed.and_then(|performed| performed.takes.get(index)),
                    performed.is_some_and(|performed| performed.needs_test),
                )
            })
            .collect()
    }

    /// The take the recording is at, once it was gone through.
    fn take_playing(&self, takes: &[Take]) -> Option<usize> {
        let at = self.stage_player.position();
        if at.is_zero() {
            return None;
        }
        takes.iter().rposition(|take| take.start <= at + NEARLY)
    }

    /// The take a mark led to and where it stands, under the wave: with the
    /// player kept in sight, a tall page may not reach it. Its button does.
    fn went_to_line(&self, takes: usize, cx: &Context<Self>) -> Option<AnyElement> {
        let went_to = self.capture.went_to.as_ref()?;
        let index = (0..takes).find(|index| went_to.is(index))?;
        let stand = self.take_stands().get(index).copied()?;
        let bardo = self.bardo.read(cx);
        let name = bardo.text_with(Text::CaptureTake, &[("n", &(index + 1).to_string())]);
        Some(
            h_flex()
                .w_full()
                .gap_2()
                .flex_wrap()
                .items_center()
                .debug_selector(|| "went-to-take".into())
                .child(
                    div()
                        .min_w_0()
                        .text_body()
                        .font_semibold()
                        .child(SharedString::from(name)),
                )
                .child(kit::chip(stand_tone(stand), tr(bardo, stand.text()), cx))
                .child(
                    kit::button(
                        "show-take",
                        tr(bardo, Text::CaptureShowTake),
                        kit::Rank::Quiet,
                    )
                    .debug_selector(|| "show-take".into())
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            let page = this.page_scroll.clone();
                            this.capture.went_to = Some(kit::Picked::new(index, page));
                            cx.notify();
                        },
                    )),
                )
                .into_any_element(),
        )
    }

    /// Takes the recording to where take `index` starts, and the page
    /// towards the take, as far as the player stays in sight.
    pub(super) fn go_to_take(&mut self, index: usize, cx: &mut Context<Self>) {
        let start = (self.narration.as_ref())
            .and_then(|view| view.capture.as_ref())
            .and_then(|capture| capture.takes.as_slice().get(index))
            .map(|take| take.start);
        if let Some(start) = start {
            self.capture.went_to = Some(
                kit::Picked::new(index, self.page_scroll.clone())
                    .keeping(Rc::clone(&self.capture.player_at)),
            );
            self.act_on_stage_video(kit::PlayerAct::Go(start), cx);
        }
    }

    /// Asks for a picture of each take's moment.
    pub(super) fn want_take_frames(&mut self, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let capture = (self.narration.as_ref()).and_then(|view| view.capture.as_ref());
        let recording =
            capture.and_then(|capture| Some((bardo.recording_path(capture)?, &capture.takes)));
        let Some((path, takes)) = recording else {
            self.capture.frames_of = None;
            return;
        };
        let frames: Vec<_> = (takes.as_slice().iter())
            .map(|take| (path.clone(), take_moment(take)))
            .collect();
        self.capture.frames_of = Some(path);
        let bardo = self.bardo.clone();
        self.take_frames
            .want_frames(frames, &bardo, |this: &mut Self| &mut this.take_frames, cx);
    }

    /// The recording with its takes on its wave, and one line of facts:
    /// the file, its voice, what the performed takes cost, the test take.
    fn render_recording(
        &self,
        capture: &Capture,
        performed: Option<&PerformedView>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let takes = capture.takes.as_slice();
        let at = self.take_playing(takes);
        let stands = self.take_stands();
        let marks = (takes.iter().zip(&stands).enumerate())
            .map(|(index, (take, stand))| kit::Mark {
                number: index,
                at: take.start,
                says: format!(
                    "{} · {} · {}",
                    clock(take.start),
                    bardo.text_with(Text::CaptureTake, &[("n", &(index + 1).to_string())]),
                    bardo.text(stand.text())
                )
                .into(),
                serious: stand.is_stuck(),
                picked: at == Some(index),
            })
            .collect();
        let video = &capture.video;
        let voice = match &capture.voice {
            CaptureVoice::Persona { voice, .. } => SharedString::from(voice.name().to_owned()),
            CaptureVoice::Own => tr(bardo, Text::CaptureVoiceOwnShort),
        };
        let fact = |fact: Fact| kit::fact(&fact, cx).into_any_element();
        let labelled = |label: Text, value: SharedString| {
            let mut fact = Fact::new(value);
            fact.label = Some(tr(bardo, label));
            fact
        };
        let details = kit::details(
            "capture-details",
            tr(bardo, Text::Details),
            [
                bardo
                    .text_with(
                        Text::CaptureSummary,
                        &[
                            ("file", &capture.file_name),
                            ("size", &picture_size(video.width, video.height)),
                            ("fps", &frame_rate(video.fps_milli)),
                            ("length", &clock(video.duration)),
                        ],
                    )
                    .into(),
                bardo
                    .text_with(
                        Text::CaptureCoverage,
                        &[("percent", &(capture.coverage / 10).to_string())],
                    )
                    .into(),
                bardo
                    .text_with(
                        Text::CaptureConfirmed,
                        &[("text", &capture.confirmation.text)],
                    )
                    .into(),
            ]
            .into_iter()
            .chain(performed.map(|performed| spend_line(bardo, &performed.spend)))
            .collect(),
        );
        let mut length = Fact::new(clock(video.duration));
        length.figure = true;
        let together = || h_flex().flex_none().max_w_full().gap_1().items_center();
        let mut facts = vec![
            fact(Fact::new(capture.file_name.clone())),
            together()
                .child(fact(length))
                .child(details)
                .into_any_element(),
            fact(labelled(Text::CaptureVoice, voice)),
        ];
        let mut under = Vec::new();
        if let Some(performed) = performed {
            self.drawn.capture(|shown| shown.spend = true);
            let spend = &performed.spend;
            let cap = spend.cap;
            let says = bardo.text_with(
                Text::TakeSpendFact,
                &[
                    ("spent", &bardo.money(spend.spent)),
                    ("cap", &bardo.money(cap)),
                ],
            );
            let spent = kit::fact(&labelled(Text::TakeSpendTitle, says.into()), cx)
                .id("capture-spent")
                // What they still need, too.
                .tooltip(kit::tip(spend_line(bardo, spend)));
            let change = (!self.capture.editing_cap).then(|| {
                kit::button(
                    "edit-take-cap",
                    tr(bardo, Text::EditTakeCap),
                    kit::Rank::Quiet,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.edit_take_cap(cap, window, cx)
                }))
            });
            facts.push(
                together()
                    .flex_wrap()
                    .child(spent)
                    .children(change)
                    .into_any_element(),
            );
            let stand = TestStand::of(performed);
            let shown = stand.is_open() || (self.capture.test_shown && performed.test.is_some());
            if let Some(says) = stand.text() {
                // Why it waits, where it does.
                let waits = (stand == TestStand::Waits).then(|| tr(bardo, Text::TestTakeNone));
                let chip = kit::chip(test_tone(stand), tr(bardo, says), cx);
                let toggle = (stand == TestStand::Approved).then(|| {
                    let label = match shown {
                        true => Text::TestHide,
                        false => Text::TestShow,
                    };
                    kit::button("show-take-test", tr(bardo, label), kit::Rank::Quiet).on_click(
                        cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.capture.test_shown = !shown;
                            let test = |watching: &Watching| watching.step == Some(TakeStep::Test);
                            if shown && this.capture.watching.as_ref().is_some_and(test) {
                                this.close_control(usize::MAX, window, cx);
                            }
                            cx.notify();
                        }),
                    )
                });
                facts.push(
                    together()
                        .child(
                            div()
                                .flex_none()
                                .text_body()
                                .text_color(look(cx).tokens.text2)
                                .child(SharedString::from(format!(
                                    "{}:",
                                    bardo.text(Text::TestTakeTitle)
                                ))),
                        )
                        .child(chip.tip_if("capture-test-stand", waits))
                        .child(guide::info(
                            bardo,
                            "capture-test-info",
                            tr(bardo, Text::TestTakeHint),
                            guide::refs::CAPTURE_TEST,
                        ))
                        .children(toggle)
                        .into_any_element(),
                );
            }
            under = self.render_takes_spend(performed, cx);
            under.extend(shown.then(|| self.render_take_test(performed, cx)));
        }
        let text2 = look(cx).tokens.text2;
        let facts = kit::flow(facts, move || {
            (div().flex_none().text_body().text_color(text2).child("·")).into_any_element()
        });
        let facts = v_flex()
            .w_full()
            .gap_2()
            .child(facts)
            .children(under)
            .debug_selector(|| "capture-facts".into());
        kit::card(cx)
            .p_3()
            .gap_3()
            .children((self.recording_player(capture, marks, cx)).map(|player| {
                let at = Rc::clone(&self.capture.player_at);
                let seen =
                    gpui_kit::canvas(move |bounds, _, _| at.set(Some(bounds)), |_, _, _, _| {});
                div()
                    .relative()
                    .w_full()
                    .child(player)
                    .child(seen.absolute().top_0().left_0().size_full())
            }))
            .children(self.went_to_line(takes.len(), cx))
            .child(kit::anchor_in(
                TourAnchor::Control(Control::CaptureTest),
                facts,
                Some(&self.page_scroll),
            ))
            .into_any_element()
    }

    /// The picture of `take`'s moment.
    fn render_take_frame(&self, capture: &Capture, take: &Take, cx: &App) -> AnyElement {
        let picture = (self.capture.frames_of.clone()).map(|path| (path, Some(take_moment(take))));
        let mut miniature = self.take_frames.filling(picture.as_ref());
        miniature.upright = capture.video.height > capture.video.width;
        kit::miniature_in_shape(&miniature, FRAME, FRAME_UPRIGHT, cx)
            .debug_selector(|| "take-frame".into())
            .into_any_element()
    }

    /// Each take with its words, times and state, and between two takes
    /// the buttons that move their cut.
    fn render_takes(
        &self,
        capture: &Capture,
        narration: &Narration,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let analyses = self
            .narration
            .as_ref()
            .map_or(&[][..], |view| view.analyses.as_slice());
        let stands = self.take_stands();
        // The test comes before every take's own steps.
        let test_leads = self
            .narration
            .as_ref()
            .and_then(|view| view.performed.as_ref())
            .is_some_and(|performed| {
                matches!(
                    TestStand::of(performed),
                    TestStand::ToMake | TestStand::ToReview
                )
            });
        // With the recording gone nothing of it can be analyzed.
        let gone = self.capture.frames_of.is_none();
        let first = (stands.iter())
            .position(|stand| stand.has_next() && !(gone && *stand == TakeStand::ToAnalyze));
        let turn = |index: usize| Turn {
            stand: stands.get(index).copied().unwrap_or(TakeStand::Ready),
            leads: !test_leads && first == Some(index),
        };
        let playing = self.take_playing(capture.takes.as_slice());
        let lit = matches!(
            self.bardo.read(cx).lit_anchor(),
            Some(TourAnchor::Control(
                Control::CaptureAnalysis | Control::CaptureControl | Control::CapturePerformed
            ))
        );
        // A part beside a take is drawn only for a take there is.
        let count = capture.takes.len();
        let mut rendered: Vec<Option<(AnyElement, AnyElement)>> = analyses
            .iter()
            .take(count)
            .enumerate()
            .map(|(index, analysis)| {
                Some(self.render_take_analysis(index, analysis, turn(index), cx))
            })
            .collect();
        let mut controls: Vec<Option<AnyElement>> = self
            .narration
            .as_ref()
            .map_or(&[][..], |view| view.controls.as_slice())
            .iter()
            .take(count)
            .enumerate()
            .map(|(index, control)| Some(self.render_take_control(index, control, turn(index), cx)))
            .collect();
        let mut performed: Vec<Option<TakeClip>> = match self
            .narration
            .as_ref()
            .and_then(|view| view.performed.as_ref().map(|performed| (view, performed)))
        {
            Some((view, performed)) => performed
                .takes
                .iter()
                .take(count)
                .enumerate()
                .map(|(index, take)| {
                    let frame = view
                        .controls
                        .get(index)
                        .filter(|control| control.outbound.sends_set_frame())
                        .map(|control| {
                            if control.mode == TakeMode::Recording {
                                Text::TakePromptFrameNoteRecording
                            } else {
                                Text::TakePromptFrameNote
                            }
                        });
                    Some(self.render_take_performed(index, performed, take, frame, turn(index), cx))
                })
                .collect(),
            None => Vec::new(),
        };
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let source = take_source(narration);
        let takes = capture.takes.as_slice();
        let words = narration.words.as_slice();
        let text = narration.text.as_str();
        let busy = self.narration_running();
        let mut list = v_flex().gap_2().child(
            h_flex()
                .gap_1()
                .items_center()
                .child(kit::section_heading(tr(bardo, Text::CaptureTakesTitle))),
        );
        // Said once: the processor runs it, which takes longer.
        if analyses
            .iter()
            .any(|view| on_cpu(&view.face) || view.depth.as_ref().is_some_and(on_cpu))
        {
            list = list.child(kit::notice(
                Tone::Info,
                tr(bardo, Text::AnalysisCpuNote),
                cx,
            ));
        }
        for (index, take) in takes.iter().enumerate() {
            let said = match (
                words.get(take.words.start),
                words.get(take.words.end.saturating_sub(1)),
            ) {
                (Some(first), Some(last)) => text[first.text.start..last.text.end].to_owned(),
                _ => String::new(),
            };
            let stand = turn(index).stand;
            let t = &look(cx).tokens;
            let muted = theme.muted_foreground;
            let went_to = self.capture.went_to.as_ref();
            let flagged = take.flag().map(|flag| match flag {
                TakeFlag::TooLong => Text::CaptureTakeTooLong,
                TakeFlag::TooShort => Text::CaptureTakeTooShort,
            });
            let row =
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        h_flex()
                            .gap_2()
                            .flex_wrap()
                            .items_center()
                            .child(div().min_w_0().text_body().font_semibold().child(
                                SharedString::from(bardo.text_with(
                                    Text::CaptureTake,
                                    &[("n", &(index + 1).to_string())],
                                )),
                            ))
                            .child(div().min_w_0().text_caption().text_color(muted).child(
                                SharedString::from(bardo.text_with(
                                    Text::CaptureTakeSpan,
                                    &[
                                        ("start", &clock(take.start)),
                                        ("end", &clock(take.end)),
                                        ("length", &bardo.seconds(take.length())),
                                    ],
                                )),
                            ))
                            .child(
                                kit::chip(stand_tone(stand), tr(bardo, stand.text()), cx)
                                    .debug_selector(move || format!("take-stand-{index}")),
                            ),
                    )
                    .child(div().text_body().child(SharedString::from(said)))
                    .children(flagged.map(|says| {
                        div()
                            .text_caption()
                            .text_color(muted)
                            .child(tr(bardo, says))
                    }));
            let done = self.parts_done(index, take);
            // A tour that lights a part shows it.
            let open = self.capture.steps_open.contains(&index) || (index == 0 && lit);
            let shown = |part: TakePart| open || !done.contains(&part);
            let anchored = |anchor: TourAnchor, element: AnyElement| {
                if index == 0 {
                    kit::anchor_in(anchor, element, Some(&self.page_scroll)).into_any_element()
                } else {
                    element
                }
            };
            let row = row
                .when(!done.is_empty(), |row| {
                    row.child(self.render_steps_done(index, &done, open, cx))
                })
                .children(
                    (rendered.get_mut(index).and_then(Option::take))
                        .filter(|_| shown(TakePart::Analysis))
                        // The mode and the analysis it needs, lit together.
                        .map(|(mode, lines)| {
                            let both = v_flex().gap_1().child(mode).child(lines);
                            anchored(
                                TourAnchor::Control(Control::CaptureAnalysis),
                                both.into_any_element(),
                            )
                        }),
                )
                .children(
                    (controls.get_mut(index).and_then(Option::take))
                        .filter(|_| shown(TakePart::Control))
                        .map(|control| {
                            anchored(TourAnchor::Control(Control::CaptureControl), control)
                        }),
                )
                .children(
                    (performed.get_mut(index).and_then(Option::take)).map(|clip| {
                        let title = div()
                            .text_caption()
                            .font_semibold()
                            .child(tr(bardo, Text::PerformedTitle));
                        let parts = v_flex()
                            .gap_1()
                            .pt_1()
                            // What is left of it says what it is.
                            .children(shown(TakePart::Model).then_some(title))
                            .children(shown(TakePart::Model).then_some(clip.model))
                            .children(clip.prompt.filter(|_| shown(TakePart::Prompt)))
                            .children(clip.making);
                        anchored(
                            TourAnchor::Control(Control::CapturePerformed),
                            parts.into_any_element(),
                        )
                    }),
                );
            let name = bardo.text_with(Text::CaptureTake, &[("n", &(index + 1).to_string())]);
            let row = kit::about(kit::well(cx), ("capture-take", index), name)
                .debug_selector(move || format!("capture-take-{index}"))
                .relative()
                .p_2()
                .when(playing == Some(index), |well| {
                    well.border_color(t.accent_edge)
                })
                .child(
                    h_flex()
                        .w_full()
                        .items_start()
                        .gap_3()
                        .child(self.render_take_frame(capture, take, cx))
                        .child(row),
                )
                .children(went_to.and_then(|went_to| went_to.reveal(&index)));
            list = list.child(row);
            if index + 1 < takes.len() {
                let held = |to| {
                    if busy {
                        Some(Text::CaptureHeldRunning)
                    } else if self.take_busy(index) || self.take_busy(index + 1) {
                        Some(Text::PerformedBusy)
                    } else if capture.takes.boundary_target(&source, index, to).is_err() {
                        Some(Text::CaptureNoCutPoint)
                    } else {
                        None
                    }
                };
                let earlier = held(BoundaryMove::Earlier).map(|why| tr(bardo, why));
                let later = held(BoundaryMove::Later).map(|why| tr(bardo, why));
                let cut = kit::buttons()
                    .justify_center()
                    .child(
                        kit::button(
                            ("capture-cut-earlier", index),
                            tr(bardo, Text::CaptureCutEarlier),
                            kit::Rank::Quiet,
                        )
                        .disabled(earlier.is_some())
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.move_cut(index, BoundaryMove::Earlier, window, cx)
                        }))
                        .tip_if(("capture-cut-earlier", index), earlier),
                    )
                    .child(
                        kit::button(
                            ("capture-cut-later", index),
                            tr(bardo, Text::CaptureCutLater),
                            kit::Rank::Quiet,
                        )
                        .disabled(later.is_some())
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.move_cut(index, BoundaryMove::Later, window, cx)
                        }))
                        .tip_if(("capture-cut-later", index), later),
                    );
                list = list.child(cut);
            }
        }
        list.into_any_element()
    }

    /// The parts of take `index` that are done. Its prompt is not while the
    /// user is at it.
    fn parts_done(&self, index: usize, take: &Take) -> Vec<TakePart> {
        let Some(view) = self.narration.as_ref() else {
            return Vec::new();
        };
        let performed = view.performed.as_ref();
        let mut done = TakePart::done(
            take,
            view.analyses.get(index),
            view.controls.get(index),
            performed.and_then(|performed| performed.takes.get(index)),
        );
        let asked = (self.capture.performed_ask.as_ref())
            .is_some_and(|(of, step, _)| *of == index && *step == PerformedStep::Prompt);
        if asked || self.capture.editing_prompt == Some(index) {
            done.retain(|part| *part != TakePart::Prompt);
        }
        done
    }

    /// The line that stands for the parts of take `index` that are done,
    /// and shows them again.
    fn render_steps_done(
        &self,
        index: usize,
        done: &[TakePart],
        open: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let count = done.len().to_string();
        let says = bardo.text_with(
            Text::counted(done.len(), Text::TakeStepsDoneOne, Text::TakeStepsDone),
            &[("n", &count)],
        );
        let model = (self.narration.as_ref())
            .and_then(|view| view.performed.as_ref()?.takes.get(index)?.model.as_ref());
        let names: Vec<String> = (done.iter())
            .map(|part| match (part, model) {
                (TakePart::Analysis, _) => bardo.text(Text::TakeStepAnalysis).into_owned(),
                (TakePart::Control, _) => bardo.text(Text::ControlTitle).into_owned(),
                // Which one it goes to is worth knowing before it is paid.
                (TakePart::Model, Some(model)) => crate::channels::take_model_title(bardo, model),
                (TakePart::Model, None) => bardo.text(Text::TakeModelLabel).into_owned(),
                (TakePart::Prompt, _) => bardo.text(Text::TakePromptLabel).into_owned(),
            })
            .collect();
        h_flex()
            .gap_2()
            .flex_wrap()
            .items_center()
            .debug_selector(move || format!("take-steps-{index}"))
            .child(crate::findings::fold(
                format!("take-steps-{index}"),
                says.into(),
                open,
                cx.listener(move |this, _: &ClickEvent, window, cx| {
                    let shown = &mut this.capture.steps_open;
                    if open {
                        shown.retain(|of| *of != index);
                        // Its control video plays in what closes.
                        let control =
                            |watching: &Watching| watching.take == index && watching.step.is_none();
                        if this.capture.watching.as_ref().is_some_and(control) {
                            this.close_control(usize::MAX, window, cx);
                        }
                    } else {
                        shown.push(index);
                    }
                    cx.notify();
                }),
            ))
            .child(
                div()
                    .min_w_0()
                    .text_caption()
                    .text_color(cx.theme().muted_foreground)
                    .child(SharedString::from(names.join(" · "))),
            )
            .into_any_element()
    }

    /// A take's mode picker, and its analysis: each part's progress and
    /// where it runs, starting or resuming it, and the checks it found.
    fn render_take_analysis(
        &self,
        index: usize,
        view: &TakeAnalysisView,
        turn: Turn,
        cx: &mut Context<Self>,
    ) -> (AnyElement, AnyElement) {
        if index == 0 {
            self.drawn.capture(|shown| shown.analysis = true);
        }
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        // Only the modes the take's model takes.
        let model = self
            .narration
            .as_ref()
            .and_then(|view| view.performed.as_ref())
            .and_then(|performed| performed.takes.get(index))
            .and_then(|take| take.model.as_ref());
        let take_busy = self.take_busy(index);
        let modes = kit::segmented(
            format!("take-mode-{}", index),
            TakeMode::ALL.map(|mode| {
                kit::Segment::from(tr(bardo, Text::TakeModeName(mode))).disabled(
                    view.mode != mode
                        && (take_busy || model.is_some_and(|model| !model.takes(mode))),
                )
            }),
            TakeMode::ALL.into_iter().position(|mode| view.mode == mode),
            cx.listener(move |this, picked: &usize, window, cx| {
                if let Some(&mode) = TakeMode::ALL.get(*picked) {
                    this.set_take_mode(index, mode, window, cx);
                }
            }),
            cx,
        );
        let not_taken = model
            .filter(|model| TakeMode::ALL.iter().any(|&mode| !model.takes(mode)))
            .map(|model| {
                bardo
                    .text_with(
                        Text::TakeModesNotTaken,
                        &[("model", &crate::channels::take_model_title(bardo, model))],
                    )
                    .into()
            });
        let why = match take_busy {
            true => Some(tr(bardo, Text::PerformedBusy)),
            false => not_taken,
        };
        let mode = h_flex()
            .gap_2()
            .flex_wrap()
            .items_center()
            .child(
                div()
                    .min_w_0()
                    .text_caption()
                    .text_color(muted)
                    .child(tr(bardo, Text::CaptureModeLabel)),
            )
            .child(modes);
        let mode = v_flex()
            .gap_1()
            .child(mode)
            .children(why.map(|why| div().text_caption().text_color(muted).child(why)))
            .into_any_element();
        // One click starts what is missing of both parts, from the recording.
        let gone = self.capture.frames_of.is_none();
        let mut offered = false;

        let mut lines = v_flex().gap_1();
        let parts = [
            (AnalysisPart::Face, Some(&view.face)),
            (AnalysisPart::Depth, view.depth.as_ref()),
        ];
        for (part, status) in parts {
            let Some(status) = status else {
                continue;
            };
            let name = bardo.text(Text::AnalysisPartName(part)).into_owned();
            let device = |gpu: bool| {
                bardo
                    .text(if gpu {
                        Text::AnalysisOnGpu
                    } else {
                        Text::AnalysisOnCpu
                    })
                    .into_owned()
            };
            let (text, button, running) = match status {
                AnalysisStatus::NotStarted => (
                    bardo.text_with(Text::AnalysisNotStarted, &[("part", &name)]),
                    Some(Text::AnalyzeTake),
                    false,
                ),
                AnalysisStatus::Queued => (
                    bardo.text_with(Text::AnalysisQueued, &[("part", &name)]),
                    None,
                    true,
                ),
                AnalysisStatus::Running {
                    progress,
                    gpu,
                    left,
                } => {
                    let percent = progress.percent().to_string();
                    let device = device(gpu.unwrap_or(true));
                    let text = match left {
                        Some(left) => bardo.text_with(
                            Text::AnalysisRunningLeft,
                            &[
                                ("part", &name),
                                ("percent", &percent),
                                ("device", &device),
                                ("left", &rough(*left)),
                            ],
                        ),
                        None => bardo.text_with(
                            Text::AnalysisRunning,
                            &[("part", &name), ("percent", &percent), ("device", &device)],
                        ),
                    };
                    (text, None, true)
                }
                AnalysisStatus::Cancelled => (
                    bardo.text_with(Text::AnalysisCancelled, &[("part", &name)]),
                    Some(Text::ResumeAnalysis),
                    false,
                ),
                AnalysisStatus::Failed { kind } => (
                    format!(
                        "{} {}",
                        bardo.text_with(Text::AnalysisFailed, &[("part", &name)]),
                        bardo.text(Text::JobFailureKindName(*kind))
                    ),
                    Some(Text::AnalyzeTake),
                    false,
                ),
                AnalysisStatus::Done { device: done } => (
                    bardo.text_with(
                        Text::AnalysisDone,
                        &[("part", &name), ("device", &device(*done == Device::Gpu))],
                    ),
                    None,
                    false,
                ),
            };
            let line = h_flex()
                .gap_2()
                .items_center()
                .flex_wrap()
                .when(running, |line| line.child(Spinner::new().xsmall()))
                .child(
                    div()
                        .min_w_0()
                        .text_caption()
                        .child(SharedString::from(text)),
                )
                .when_some(button.filter(|_| !gone), |line, label| {
                    let asked = match std::mem::replace(&mut offered, true) {
                        true => kit::Rank::Quiet.into(),
                        false => turn.asked(TakeStand::ToAnalyze),
                    };
                    line.child(
                        kit::button(
                            ("take-analyze", index * 2 + part as usize),
                            tr(bardo, label),
                            asked,
                        )
                        .debug_selector(move || format!("take-analyze-{index}"))
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.analyze_take(index, window, cx)
                            },
                        )),
                    )
                });
            lines = lines.child(line);
        }
        if view.redone && !matches!(view.face, AnalysisStatus::Done { .. }) {
            lines = lines.child(
                div()
                    .text_caption()
                    .text_color(muted)
                    .child(tr(bardo, Text::AnalysisRedone)),
            );
        }
        if let Some(checks) = view.checks {
            lines = lines.child(self.render_checks(&checks, cx));
        }
        (mode, lines.into_any_element())
    }

    /// A take's control video: where its build is, the set in Depth mode,
    /// what leaves the computer, its player and Approve.
    fn render_take_control(
        &self,
        index: usize,
        view: &ControlVideoView,
        turn: Turn,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let set = (view.mode == TakeMode::Depth).then(|| self.render_take_set(index, view, cx));
        if index == 0 {
            self.drawn.capture(|shown| {
                shown.control = true;
                shown.set = set.is_some();
                shown.review = matches!(view.status, ControlStatus::Ready { .. });
            });
        }
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let small = |text: SharedString| div().min_w_0().text_caption().child(text);
        let mut section = v_flex().gap_1().pt_1().child(
            h_flex().gap_1().items_center().child(
                div()
                    .text_caption()
                    .font_semibold()
                    .child(tr(bardo, Text::ControlTitle)),
            ),
        );

        if let Some(set) = set {
            section = section.child(set);
        }

        // Where the build is, with what starts or stops it.
        let (text, button, running): (String, Option<Text>, bool) = match &view.status {
            ControlStatus::Waiting => (bardo.text(Text::ControlWaiting).into_owned(), None, false),
            ControlStatus::NotBuilt => (
                bardo.text(Text::ControlNotBuilt).into_owned(),
                Some(Text::ControlBuild),
                false,
            ),
            ControlStatus::Queued => (bardo.text(Text::ControlQueued).into_owned(), None, true),
            ControlStatus::Building { progress } => (
                bardo.text_with(
                    Text::ControlBuilding,
                    &[("percent", &progress.percent().to_string())],
                ),
                None,
                true,
            ),
            ControlStatus::Cancelled => (
                bardo.text(Text::ControlCancelled).into_owned(),
                Some(Text::ControlBuildAgain),
                false,
            ),
            ControlStatus::Failed { kind } => (
                format!(
                    "{} {}",
                    bardo.text(Text::ControlFailed),
                    bardo.text(Text::JobFailureKindName(*kind))
                ),
                Some(Text::ControlBuildAgain),
                false,
            ),
            ControlStatus::Ready { .. } => {
                let built = view.built.as_ref();
                let megabytes = built.map_or(0.0, |b| b.bytes as f64 / 1_000_000.0);
                let size =
                    format!("{megabytes:.1}").replace('.', &bardo.text(Text::DecimalSeparator));
                (
                    bardo.text_with(Text::ControlReady, &[("size", &size)]),
                    None,
                    false,
                )
            }
        };
        let job = view.job;
        section = section.child(
            h_flex()
                .gap_2()
                .items_center()
                .flex_wrap()
                .when(running, |line| line.child(Spinner::new().xsmall()))
                .child(small(SharedString::from(text)))
                .when_some(button, |line, label| {
                    line.child(
                        kit::button(
                            ("control-build", index),
                            tr(bardo, label),
                            turn.asked(TakeStand::ToBuild),
                        )
                        .disabled(self.take_busy(index))
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.build_control(index, window, cx)
                        }))
                        .tip_if(
                            ("control-build", index),
                            self.take_busy(index)
                                .then(|| tr(bardo, Text::PerformedBusy)),
                        ),
                    )
                })
                .when_some(job.filter(|_| running), |line, job| {
                    line.child(
                        kit::button(
                            ("control-stop", index),
                            tr(bardo, Text::ControlStopBuild),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| this.stop_control(job, cx),
                        )),
                    )
                }),
        );

        // What leaves the computer with it.
        section =
            section.child(small(tr(bardo, Text::ControlOutbound(view.outbound))).text_color(muted));
        if view.outbound.sends_set_frame() {
            section = section.child(small(tr(bardo, Text::ControlSetFrame)).text_color(muted));
        }
        if view.approval_lost && !view.is_approved() {
            section = section.child(kit::notice(
                Tone::Warning,
                tr(bardo, Text::ControlApprovalLost),
                cx,
            ));
        }
        if let Some(built) = view.built.as_ref().filter(|b| b.uncovered > 0) {
            section = section.child(kit::notice(
                Tone::Danger,
                SharedString::from(bardo.text_with(
                    Text::counted(
                        built.uncovered,
                        Text::ControlUncoveredOne,
                        Text::ControlUncovered,
                    ),
                    &[
                        ("n", &built.uncovered.to_string()),
                        ("frames", &built.frames.to_string()),
                    ],
                )),
                cx,
            ));
        }
        // The uncovered frames say why above.
        let blocked = match view.block {
            Some(ApprovalBlock::SeveralFaces) => Some(Text::ControlSeveralFacesBlocked),
            Some(ApprovalBlock::Length(_)) => Some(Text::ControlLengthBlocked),
            Some(ApprovalBlock::Uncovered) | None => None,
        };
        if let Some(blocked) = blocked {
            section = section.child(kit::said(Tone::Danger, blocked, bardo, cx));
        }

        if let ControlStatus::Ready { approved } = view.status {
            let watching = self
                .capture
                .watching
                .as_ref()
                .filter(|watching| watching.take == index && watching.step.is_none());
            if let Some(watching) = watching {
                section = section.child(render_player(bardo, watching, muted));
            }
            let playing = watching.is_some_and(|watching| watching.player.is_playing());
            let actions = h_flex()
                .gap_2()
                .items_center()
                .flex_wrap()
                .child(
                    kit::button(
                        ("control-play", index),
                        tr(
                            bardo,
                            if playing {
                                Text::ControlStopPlaying
                            } else {
                                Text::ControlPlay
                            },
                        ),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.toggle_control(index, window, cx)
                        },
                    )),
                )
                .map(|row| {
                    if approved {
                        row.child(kit::chip(
                            Tone::Success,
                            tr(bardo, Text::ControlApproved),
                            cx,
                        ))
                    } else {
                        row.child(
                            kit::button(
                                ("control-approve", index),
                                tr(bardo, Text::ControlApprove),
                                turn.asked(TakeStand::ToApprove),
                            )
                            .disabled(!view.can_approve())
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.approve_control(index, window, cx)
                            }))
                            // The notices above say what it is held by.
                            .tip_if(
                                ("control-approve", index),
                                blocked.map(|why| tr(bardo, why)),
                            ),
                        )
                    }
                });
            section = section.child(actions);
        }
        section.into_any_element()
    }

    /// A take's performed clip: its take model, its prompt, and its draft
    /// and final with what makes, reviews and uses them.
    fn render_take_performed(
        &self,
        index: usize,
        performed: &PerformedView,
        view: &PerformedTakeView,
        frame: Option<Text>,
        turn: Turn,
        cx: &mut Context<Self>,
    ) -> TakeClip {
        if index == 0 {
            self.drawn.capture(|shown| shown.performed = true);
        }
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let small = |text: SharedString| div().min_w_0().text_caption().child(text);
        let busy = view.is_busy();
        let blocked = view.block.is_some();
        // Why what only waits for the take to be free is off.
        let busy_says = busy.then(|| tr(bardo, Text::PerformedBusy));
        let prompt_held = (busy_says.clone()).or_else(|| {
            // Said with its button at the take model, which a block keeps open.
            view.block
                .map(|block| kit::tip_words(Text::PerformedBlocked(block), bardo))
        });
        // The provider the take model runs on, as the texts name it.
        let provider = view.model.as_ref().map(|model| model.id.provider());
        let provider_name = provider
            .map(|provider| bardo.text(Text::ProviderName(provider)).into_owned())
            .unwrap_or_default();
        let with_provider =
            |text: Text| SharedString::from(bardo.text_with(text, &[("provider", &provider_name)]));
        let info = |id: &'static str, hint: Text, at| {
            (index == 0).then(|| guide::info(bardo, id, tr(bardo, hint), at))
        };
        let mut section = v_flex().gap_1();

        // Its take model (#329): provider, model, version and variant; the
        // channel's named under it.
        let screen = cx.entity().downgrade();
        let on_pick: crate::model_picker::OnModel = std::rc::Rc::new(move |model, window, cx| {
            if let Some(model) = model {
                let _ = screen.update(cx, |this, cx| {
                    this.set_take_model(index, Some(model), window, cx);
                });
            }
        });
        let picker = crate::model_picker::ModelPicker::new(
            format!("take-model-{index}"),
            performed
                .models
                .iter()
                .map(|model| (model.id.clone(), model.name.clone()))
                .collect(),
            view.model.as_ref().map(|model| model.id.clone()),
            on_pick,
        )
        .disabled(busy)
        .compact()
        .render(bardo, cx);
        let channel = performed.channel_model.as_ref().map(|model| {
            small(SharedString::from(bardo.text_with(
                Text::TakeModelChannelTag,
                &[("model", &crate::channels::take_model_title(bardo, model))],
            )))
            .text_color(muted)
        });
        section = section.child(
            v_flex()
                .gap_1()
                .child(small(tr(bardo, Text::TakeModelLabel)).text_color(muted))
                .child(picker)
                .children(channel),
        );
        if let Some(block) = view.block {
            let text = Text::PerformedBlocked(block);
            section = section.child(kit::said(Tone::Warning, text, bardo, cx));
        }
        if let Some(preflight) = view.preflight.as_ref().filter(|_| !blocked) {
            if index == 0 {
                self.drawn.capture(|shown| shown.preflight = true);
            }
            section = section.child(self.render_preflight(
                index,
                view,
                preflight,
                performed.look_face,
                cx,
            ));
        }

        // Its prompt; a blocked take with none, and nothing under way, has
        // nothing to show yet.
        if blocked && !busy && view.prompt.is_none() && self.capture.editing_prompt != Some(index) {
            return TakeClip {
                model: section.into_any_element(),
                prompt: None,
                making: None,
            };
        }
        let model = section.into_any_element();
        let mut section = v_flex().gap_1().child(
            h_flex()
                .gap_1()
                .items_center()
                .child(
                    div()
                        .text_caption()
                        .font_semibold()
                        .child(tr(bardo, Text::TakePromptLabel)),
                )
                .children(info(
                    "capture-take-prompt-info",
                    Text::TakePromptHint,
                    guide::refs::CAPTURE_TAKE_PROMPT,
                )),
        );
        let writing = view
            .prompt_job
            .as_ref()
            .filter(|job| job.state().is_active());
        if self.capture.editing_prompt == Some(index) {
            section = section
                .child(
                    kit::text_area(&self.take_prompt_editor)
                        .called(tr(bardo, Text::TakePromptLabel)),
                )
                .child(
                    kit::buttons()
                        .child(
                            kit::button(
                                ("save-take-prompt", index),
                                tr(bardo, Text::SaveTakePrompt),
                                kit::Rank::Secondary,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| {
                                    this.save_take_prompt(window, cx)
                                },
                            )),
                        )
                        .child(
                            kit::button(
                                ("cancel-take-prompt", index),
                                tr(bardo, Text::CancelTakePrompt),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, _, cx| {
                                    this.close_take_prompt(this.take_field(index));
                                    cx.notify();
                                },
                            )),
                        )
                        .children(
                            self.take_unsaved(cx)
                                .then(|| self.unsaved_chip("take-unsaved", cx)),
                        ),
                );
        } else if let Some(prompt) = &view.prompt {
            section = section
                .child(small(SharedString::from(prompt.text.clone())))
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .items_center()
                        .when(prompt.edited, |row| {
                            row.child(kit::chip(Tone::Info, tr(bardo, Text::TakePromptEdited), cx))
                        })
                        .child(
                            kit::line_start_if(
                                !prompt.edited,
                                kit::button(
                                    ("edit-take-prompt", index),
                                    tr(bardo, Text::EditTakePrompt),
                                    kit::Rank::Quiet,
                                )
                                .disabled(busy)
                                .on_click(cx.listener(
                                    move |this, _: &ClickEvent, window, cx| {
                                        this.edit_take_prompt(index, window, cx)
                                    },
                                )),
                            )
                            .tip_if(("edit-take-prompt", index), busy_says.clone()),
                        )
                        .child(
                            kit::paid(
                                ("rewrite-take-prompt", index),
                                tr(bardo, Text::WriteTakePromptAgain),
                                kit::Rank::Quiet,
                                view.price_of(PerformedStep::Prompt)
                                    .filter(|_| !busy)
                                    .and_then(|estimate| usual_price(bardo, estimate)),
                            )
                            .held(prompt_held.clone())
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| {
                                    this.performed_step(
                                        index,
                                        PerformedStep::Prompt,
                                        BudgetConsent::Ask,
                                        window,
                                        cx,
                                    )
                                },
                            )),
                        ),
                );
        } else if writing.is_none() {
            section = section.child(
                h_flex().gap_2().items_center().child(
                    kit::paid(
                        ("write-take-prompt", index),
                        tr(bardo, Text::WriteTakePrompt),
                        turn.asked(TakeStand::ToPrompt),
                        view.price_of(PerformedStep::Prompt)
                            .filter(|_| !busy)
                            .and_then(|estimate| usual_price(bardo, estimate)),
                    )
                    .held(prompt_held.clone())
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.performed_step(
                                index,
                                PerformedStep::Prompt,
                                BudgetConsent::Ask,
                                window,
                                cx,
                            )
                        },
                    )),
                ),
            );
            if let Some(frame) = frame {
                section = section.child(small(tr(bardo, frame)).text_color(muted));
            }
        }
        match view.prompt_job.as_ref() {
            Some(job) if job.state().is_active() => {
                section = section.child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(Spinner::new().xsmall())
                        .child(small(tr(bardo, Text::TakePromptWriting))),
                );
            }
            Some(job) if job.state() == JobState::Failed => {
                let kind = job.failure().map(|failure| failure.kind);
                let mut text = bardo.text(Text::TakePromptFailed).into_owned();
                if let Some(kind) = kind {
                    text = format!("{text} {}", bardo.text(Text::JobFailureKindName(kind)));
                }
                section = section.child(kit::notice(Tone::Danger, SharedString::from(text), cx));
            }
            _ => {}
        }

        let asked = |of_prompt: bool| {
            (self.capture.performed_ask.as_ref())
                .filter(|(take, step, _)| {
                    let test = *step == PerformedStep::Make(TakeStep::Test);
                    *take == index && !test && of_prompt == (*step == PerformedStep::Prompt)
                })
                .map(|(_, step, ask)| self.render_performed_ask(index, *step, ask, cx))
        };
        let prompt = Some(section.children(asked(true)).into_any_element());

        // Its draft and final. Before its prompt there is nothing to say
        // of them, unless one was made or is under way.
        let started = view.job.is_some() || view.pending || view.used > 0;
        if view.prompt.is_none() && view.draft.is_none() && view.final_take.is_none() && !started {
            return TakeClip {
                model,
                prompt,
                making: None,
            };
        }
        let mut section = v_flex().gap_1();
        let check_again = || {
            kit::button(
                ("check-take", index),
                tr(bardo, Text::CheckTakeAgain),
                turn.asked(TakeStand::ToCheck),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.check_take_again(index, window, cx)
            }))
        };
        let job = view.job.as_ref();
        match job {
            Some((job, step)) if job.state().is_active() => {
                let text = match (job.state(), step) {
                    (JobState::Queued, _) => Text::TakeQueued,
                    (_, TakeStep::Draft) => Text::TakeMakingDraft,
                    (_, TakeStep::Final) => Text::TakeMakingFinal,
                    (_, TakeStep::Test) => Text::TakeMakingTest,
                };
                let id = job.id();
                section = section.child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .items_center()
                        .child(Spinner::new().xsmall())
                        .child(small(with_provider(text)))
                        .child(
                            kit::button(
                                ("stop-take", index),
                                tr(bardo, Text::StopTakeWaiting),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, _, cx| this.stop_control(id, cx),
                            )),
                        ),
                );
            }
            Some((job, _)) if job.state() == JobState::Cancelled && view.pending => {
                section = section
                    .child(kit::notice(
                        Tone::Info,
                        with_provider(Text::TakeStoppedWaiting),
                        cx,
                    ))
                    .child(h_flex().child(check_again()));
            }
            Some((job, _)) if job.state() == JobState::Failed => {
                let failure = job.failure();
                if let Some(failure) =
                    failure.filter(|failure| failure.kind == JobFailureKind::Declined)
                {
                    section = section
                        .child(kit::notice(
                            Tone::Danger,
                            with_provider(Text::TakeRefused),
                            cx,
                        ))
                        // ModelArk says which rule and why; Higgsfield does
                        // not.
                        .when(failure.detail != bardo_app::TAKE_REFUSED, |section| {
                            section.child(
                                small(SharedString::from(failure.detail.clone())).text_color(muted),
                            )
                        });
                } else {
                    let reason = failure.map_or_else(String::new, |failure| {
                        bardo
                            .text(Text::JobFailureKindName(failure.kind))
                            .into_owned()
                    });
                    section = section
                        .child(kit::notice(
                            Tone::Danger,
                            SharedString::from(
                                bardo.text_with(Text::TakeFailed, &[("reason", &reason)]),
                            ),
                            cx,
                        ))
                        .children(failure.map(|failure| {
                            small(SharedString::from(failure.detail.clone())).text_color(muted)
                        }))
                        .when(view.pending, |section| {
                            section.child(h_flex().child(check_again()))
                        });
                }
            }
            _ => {}
        }

        let watching = |step: TakeStep| {
            self.capture
                .watching
                .as_ref()
                .filter(|watching| watching.take == index && watching.step == Some(step))
        };
        let play = |step: TakeStep, label: Text| {
            let playing = watching(step).is_some_and(|watching| watching.player.is_playing());
            kit::button(
                SharedString::from(format!("play-take-{}-{index}", step.code())),
                tr(
                    bardo,
                    if playing {
                        Text::ControlStopPlaying
                    } else {
                        label
                    },
                ),
                kit::Rank::Quiet,
            )
        };
        let length = view.length;
        let made_lines = |made: &TakeResult, ready: Option<Text>| {
            let mut lines = Vec::new();
            if let Some(ready) = ready {
                lines.push(
                    small(SharedString::from(bardo.text_with(
                        ready,
                        &[("seconds", &bardo.seconds(made.duration))],
                    )))
                    .into_any_element(),
                );
            }
            if let Some(note) = length_note(bardo, made.duration, length) {
                lines.push(
                    small(SharedString::from(note))
                        .text_color(muted)
                        .into_any_element(),
                );
            }
            lines
        };
        let editing = self.capture.editing_prompt == Some(index);
        let make_held =
            making_held(view, performed.needs_test, editing).map(|why| kit::tip_words(why, bardo));
        let make = |id: &'static str, label: Text, step: TakeStep, next: bool| {
            // The step that comes next for the take stands out, another way
            // to it does not.
            let rank = match (next, step) {
                (true, TakeStep::Final) => turn.asked(TakeStand::ToFinish),
                (true, _) => turn.asked(TakeStand::ToDraft),
                (false, _) => kit::Rank::Quiet.into(),
            };
            let price = view
                .price_of(PerformedStep::Make(step))
                .filter(|_| !busy)
                .and_then(|estimate| usual_price(bardo, estimate));
            let button =
                kit::paid((id, index), tr(bardo, label), rank, price).held(make_held.clone());
            button.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.performed_step(
                    index,
                    PerformedStep::Make(step),
                    BudgetConsent::Ask,
                    window,
                    cx,
                )
            }))
        };

        // What tells about drafts and finals: at the side of the button that
        // makes one, or after the note of a final that is due.
        let final_due = view.next == PerformedStep::Make(TakeStep::Final);
        let mut told = info(
            "capture-draft-final-info",
            Text::TakeMakeHint,
            // What ModelArk and Kling change has its own section.
            match view.model.as_ref() {
                Some(model) if model.finishes_draft => guide::refs::CAPTURE_BYTEPLUS,
                Some(model) if model.id.provider() == Provider::Kling => guide::refs::CAPTURE_KLING,
                _ => guide::refs::CAPTURE_DRAFT_FINAL,
            },
        );
        let telling = |button: kit::Paid, told: &mut Option<_>| match told.take() {
            Some(mark) if !final_due => button.mark(mark),
            kept => {
                *told = kept;
                button
            }
        };

        if performed.needs_test && !blocked && view.prompt.is_some() {
            section = section.child(small(tr(bardo, Text::PerformedTestFirst)).text_color(muted));
        }
        if view.has_drafts() {
            match &view.draft {
                Some(draft) => {
                    let approved = draft.accepted_at.is_some();
                    section = section.children(made_lines(
                        draft,
                        Some(if approved {
                            Text::TakeDraftApproved
                        } else {
                            Text::TakeDraftReady
                        }),
                    ));
                    // A draft the final finishes has a deadline.
                    if view.expired {
                        section = section.child(kit::notice(
                            Tone::Warning,
                            tr(bardo, Text::PerformedDraftExpired),
                            cx,
                        ));
                    } else if view.finished {
                        section = section.child(
                            small(tr(bardo, Text::PerformedDraftFinished)).text_color(muted),
                        );
                    } else if let Some(deadline) = draft.deadline {
                        section = section.child(
                            small(SharedString::from(bardo.text_with(
                                Text::TakeDraftDeadline,
                                &[("when", &bardo.take_deadline_text(deadline))],
                            )))
                            .text_color(muted),
                        );
                    }
                    if let Some(watching) = watching(TakeStep::Draft) {
                        section = section.child(render_player(bardo, watching, muted));
                    }
                    let mut row = h_flex().gap_2().flex_wrap().items_center().child(
                        play(TakeStep::Draft, Text::PlayTakeDraft).on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.toggle_take_result(index, TakeStep::Draft, window, cx)
                            },
                        )),
                    );
                    row = if approved {
                        row.child(
                            kit::button(
                                ("back-to-drafts", index),
                                tr(bardo, Text::BackToTakeDrafts),
                                kit::Rank::Quiet,
                            )
                            .disabled(busy)
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.performed_action(window, cx, |bardo, id| {
                                    bardo.back_to_take_drafts(id, index)
                                });
                            }))
                            .tip_if(("back-to-drafts", index), busy_says.clone()),
                        )
                        // Past its deadline, or finished, only a new draft
                        // goes on.
                        .when(view.expired || view.finished, |row| {
                            row.child(telling(
                                make(
                                    "regenerate-draft",
                                    Text::RegenerateTakeDraft,
                                    TakeStep::Draft,
                                    true,
                                ),
                                &mut told,
                            ))
                        })
                    } else if view.expired {
                        row.child(telling(
                            make(
                                "regenerate-draft",
                                Text::RegenerateTakeDraft,
                                TakeStep::Draft,
                                true,
                            ),
                            &mut told,
                        ))
                    } else {
                        row.child(
                            kit::button(
                                ("approve-draft", index),
                                tr(bardo, Text::ApproveTakeDraft),
                                turn.asked(TakeStand::DraftToReview),
                            )
                            .disabled(busy)
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.performed_action(window, cx, |bardo, id| {
                                    bardo.approve_take_draft(id, index)
                                });
                            }))
                            .tip_if(("approve-draft", index), busy_says.clone()),
                        )
                        .child(telling(
                            make(
                                "regenerate-draft",
                                Text::RegenerateTakeDraft,
                                TakeStep::Draft,
                                false,
                            ),
                            &mut told,
                        ))
                    };
                    section = section.child(row);
                }
                None => {
                    let note = match view.model.as_ref() {
                        Some(model) if model.finishes_draft => Text::TakeDraftFinishNote,
                        Some(model) if model.draft_optional() => Text::TakeDraftOptionalNote,
                        _ => Text::TakeDraftNote,
                    };
                    section = section
                        .child(small(tr(bardo, note)).text_color(muted))
                        .when(view.prompt.is_some(), |section| {
                            section.child(h_flex().child(telling(
                                make("make-draft", Text::MakeTakeDraft, TakeStep::Draft, true),
                                &mut told,
                            )))
                        });
                }
            }
        }

        // An optional draft can be skipped: the final straight away.
        if view.skip_draft.is_some() && view.prompt.is_some() {
            section = section.child(make(
                "make-final-skip-draft",
                Text::MakeTakeFinalSkipDraft,
                TakeStep::Final,
                false,
            ));
        }
        let mut paid_note = false;
        match &view.final_take {
            Some(made) => {
                section = section.children(made_lines(made, Some(Text::TakeFinalReady)));
                if let Some(watching) = watching(TakeStep::Final) {
                    section = section.child(render_player(bardo, watching, muted));
                }
                section =
                    section.child(
                        h_flex()
                            .gap_2()
                            .flex_wrap()
                            .items_center()
                            .child(play(TakeStep::Final, Text::PlayTakeFinal).on_click(
                                cx.listener(move |this, _: &ClickEvent, window, cx| {
                                    this.toggle_take_result(index, TakeStep::Final, window, cx)
                                }),
                            ))
                            .child(
                                h_flex()
                                    .gap_1()
                                    .items_center()
                                    .child(
                                        kit::button(
                                            ("use-take", index),
                                            tr(bardo, Text::UsePerformedTake),
                                            turn.asked(TakeStand::ToUse),
                                        )
                                        .debug_selector(move || format!("use-take-{index}"))
                                        .disabled(busy)
                                        .on_click(cx.listener(
                                            move |this, _: &ClickEvent, window, cx| {
                                                this.use_performed_take(index, window, cx)
                                            },
                                        ))
                                        .tip_if(("use-take", index), busy_says.clone()),
                                    )
                                    // The note under the row tells of a final due.
                                    .children(told.take_if(|_| !final_due)),
                            )
                            .when(final_due, |row| {
                                row.child(make(
                                    "make-final-again",
                                    Text::MakeTakeFinalAgain,
                                    TakeStep::Final,
                                    false,
                                ))
                            }),
                    );
                paid_note = final_due;
            }
            None if final_due && view.prompt.is_some() => {
                section = section.child(h_flex().child(make(
                    "make-final",
                    Text::MakeTakeFinal,
                    TakeStep::Final,
                    true,
                )));
                paid_note = true;
            }
            None => {}
        }

        let paid_note =
            paid_note.then(|| small(tr(bardo, Text::TakeFinalPaidNote)).text_color(muted));
        if paid_note.is_some() || told.is_some() {
            section = section.child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .children(paid_note)
                    .children(told),
            );
        }
        section = section.children(asked(false));
        if self.capture.used == Some(index) {
            section = section.child(kit::notice(
                Tone::Success,
                tr(bardo, Text::PerformedUsedNow),
                cx,
            ));
        } else if view.used > 0 {
            section = section.child(
                small(SharedString::from(bardo.text_with(
                    Text::PerformedUsed,
                    &[("n", &view.used.to_string())],
                )))
                .text_color(muted),
            );
        }
        if view.used > 0 {
            // Where it is placed.
            section = section.child(kit::line_start(
                kit::button(
                    ("take-open-edit", index),
                    tr(bardo, Text::StageVideoOpenEdit),
                    kit::Rank::Quiet,
                )
                .debug_selector(move || format!("take-open-edit-{index}"))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.open_editor_at(EditorAt::Media, cx);
                })),
            ));
        }
        if performed.realistic && view.final_take.is_some() {
            section =
                section.child(small(tr(bardo, Text::PerformedRealisticNote)).text_color(muted));
        }
        TakeClip {
            model,
            prompt,
            making: Some(section.into_any_element()),
        }
    }

    /// Asks before a paid take that would reach a budget or the video's
    /// cap: "make it anyway" sends it with the user's word.
    fn render_performed_ask(
        &self,
        index: usize,
        step: PerformedStep,
        ask: &PerformedAsk,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let confirm = cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.performed_step(index, step, BudgetConsent::Confirmed, window, cx)
        });
        let cancel = cx.listener(|this, _: &ClickEvent, _, cx| {
            this.capture.performed_ask = None;
            cx.notify();
        });
        let id = format!("performed-{}-{index}", step_code(step));
        match ask {
            PerformedAsk::Budget(estimate) => {
                budget_question(SharedString::from(id), bardo, estimate, cx, confirm, cancel)
            }
            PerformedAsk::Cap(spend, estimate) => kit::card(cx)
                .p_3()
                .gap_2()
                .border_color(cx.theme().danger)
                .child(
                    kit::notice(Tone::Danger, tr(bardo, Text::TakeCapReachedTitle), cx)
                        .font_semibold(),
                )
                .child(div().text_body().child(spend_line(bardo, spend)))
                // A budget it also reaches is asked about in the same card.
                .children(
                    estimate
                        .providers
                        .iter()
                        .filter(|provider| provider.level == Some(BudgetLevel::Reached))
                        .map(|provider| div().text_body().child(over_line(bardo, provider))),
                )
                // And so are the video's cap and a model without a price.
                .children(cap_line(bardo, estimate))
                .children(
                    unknown_lines(bardo, estimate)
                        .into_iter()
                        .map(|line| div().text_body().child(line)),
                )
                .child(div().text_body().child(tr(bardo, Text::TakeCapQuestion)))
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            kit::button(
                                SharedString::from(format!("{id}-confirm")),
                                tr(bardo, Text::TakeCapConfirm),
                                kit::Rank::Danger,
                            )
                            .on_click(confirm),
                        )
                        .child(
                            kit::button(
                                SharedString::from(format!("{id}-cancel")),
                                tr(bardo, Text::BudgetCancel),
                                kit::Rank::Quiet,
                            )
                            .on_click(cancel),
                        ),
                )
                .into_any_element(),
        }
    }

    /// A take's preflight checks: each one's outcome, why a failed one
    /// failed, and Send anyway while one holds the take back.
    fn render_preflight(
        &self,
        index: usize,
        view: &PerformedTakeView,
        preflight: &Preflight,
        look_face: LookFace,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let muted = cx.theme().muted_foreground;
        let small = |text: SharedString| div().min_w_0().text_caption().child(text);
        let mut pills = h_flex().gap_1().flex_wrap().items_center();
        for result in &preflight.results {
            let tone = match result.outcome {
                PreflightOutcome::Passed => Tone::Success,
                PreflightOutcome::Failed => Tone::Danger,
                PreflightOutcome::Unknown => Tone::Neutral,
            };
            pills = pills.child(kit::chip(
                tone,
                tr(bardo, Text::PreflightCheckName(result.check)),
                cx,
            ));
        }
        let mut section = v_flex()
            .gap_1()
            .child(
                h_flex().gap_1().items_center().child(
                    div()
                        .text_caption()
                        .font_semibold()
                        .child(tr(bardo, Text::PreflightTitle)),
                ),
            )
            .child(pills);
        for check in preflight.failed() {
            let line = match (check, preflight.capture, preflight.look) {
                (PreflightCheck::Framing, Some(capture), Some(look)) => {
                    SharedString::from(bardo.text_with(
                        Text::PreflightFramingFailed,
                        &[
                            ("capture", &bardo.text(Text::BodyFramingName(capture))),
                            ("look", &bardo.text(Text::BodyFramingName(look))),
                        ],
                    ))
                }
                (PreflightCheck::Framing, ..) if look_face == LookFace::NoFace => {
                    tr(bardo, Text::PreflightLookNoFace)
                }
                (check, ..) => tr(bardo, Text::PreflightCheckFailed(check)),
            };
            section = section.child(small(line).text_color(muted));
        }
        let read = |check| preflight.outcome(check) == Some(PreflightOutcome::Unknown);
        // Analyzed, but before the measures the checks read existed.
        if read(PreflightCheck::Motion) && !read(PreflightCheck::OnePerson) {
            section = section.child(small(tr(bardo, Text::PreflightReanalyze)).text_color(muted));
        }
        if read(PreflightCheck::Framing) && look_face == LookFace::Unmeasured {
            section =
                section.child(small(tr(bardo, Text::PreflightLookMeasuring)).text_color(muted));
        }
        if view.preflight_holds() {
            section = section
                .child(kit::notice(
                    Tone::Warning,
                    tr(bardo, Text::PreflightFailedNote),
                    cx,
                ))
                .child(
                    h_flex().child(
                        kit::button(
                            ("send-take-anyway", index),
                            tr(bardo, Text::SendTakeAnyway),
                            kit::Rank::Secondary,
                        )
                        .disabled(view.is_busy())
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.performed_action(window, cx, |bardo, id| {
                                bardo.send_take_anyway(id, index)
                            });
                        }))
                        .tip_if(
                            ("send-take-anyway", index),
                            view.is_busy().then(|| tr(bardo, Text::PerformedBusy)),
                        ),
                    ),
                );
        } else if preflight.holds() {
            section = section.child(h_flex().child(kit::chip(
                Tone::Warning,
                tr(bardo, Text::PreflightOverridden),
                cx,
            )));
        } else if preflight
            .results
            .iter()
            .all(|result| result.outcome == PreflightOutcome::Passed)
        {
            section = section.child(small(tr(bardo, Text::PreflightPassed)).text_color(muted));
        }
        section.into_any_element()
    }

    /// What there is to say of what the performed takes cost, and their
    /// cap while it is being changed.
    fn render_takes_spend(&self, performed: &PerformedView, cx: &Context<Self>) -> Vec<AnyElement> {
        let bardo = self.bardo.read(cx);
        let muted = cx.theme().muted_foreground;
        let spend = &performed.spend;
        let mut said = Vec::new();
        if spend.partial {
            said.push(
                div()
                    .text_caption()
                    .text_color(muted)
                    .child(tr(bardo, Text::TakeSpendPartial))
                    .into_any_element(),
            );
        }
        if spend.projected() > spend.cap {
            said.push(
                kit::notice(Tone::Warning, tr(bardo, Text::TakeSpendOver), cx).into_any_element(),
            );
        }
        if self.capture.editing_cap {
            said.push(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .items_center()
                    .child(
                        div()
                            .min_w_0()
                            .text_caption()
                            .text_color(muted)
                            .child(tr(bardo, Text::TakeCapLabel)),
                    )
                    .child(div().w(kit::scaled(120.)).child(
                        kit::input(&self.take_cap_input).called(tr(bardo, Text::TakeCapLabel)),
                    ))
                    .child(
                        kit::button(
                            "save-take-cap",
                            tr(bardo, Text::SaveTakeCap),
                            kit::Rank::Secondary,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| this.save_take_cap(None, window, cx),
                        )),
                    )
                    .child(
                        kit::button(
                            "cancel-take-cap",
                            tr(bardo, Text::BudgetCancel),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.capture.editing_cap = false;
                                this.capture.cap_note = None;
                                cx.notify();
                            },
                        )),
                    )
                    .when(performed.own_cap, |row| {
                        row.child(
                            kit::button(
                                "reset-take-cap",
                                tr(bardo, Text::ResetTakeCap),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| {
                                    this.save_take_cap(Some(String::new()), window, cx)
                                },
                            )),
                        )
                    })
                    .into_any_element(),
            );
        }
        if let Some((tone, note)) = self.capture.cap_note {
            said.push(kit::said(tone, note, bardo, cx).into_any_element());
        }
        said
    }

    /// The capture's test take: a few seconds of one take, to approve
    /// before any draft or final is paid for.
    fn render_take_test(&self, performed: &PerformedView, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let muted = cx.theme().muted_foreground;
        let small = |text: SharedString| div().min_w_0().text_caption().child(text);
        let mut card = kit::well(cx)
            .p_2()
            .gap_1()
            .debug_selector(|| "take-test".into());
        let take = performed.test_take;
        let model = take
            .and_then(|index| performed.takes.get(index))
            .and_then(|view| view.model.as_ref());
        let provider_name = model
            .map(|model| {
                bardo
                    .text(Text::ProviderName(model.id.provider()))
                    .into_owned()
            })
            .unwrap_or_default();
        let busy = performed.test_busy();
        let job: Option<&Job> = performed.test_job.as_ref();
        match job {
            Some(job) if job.state().is_active() => {
                let text = if job.state() == JobState::Queued {
                    bardo.text(Text::TakeQueued).into_owned()
                } else {
                    bardo.text_with(Text::TakeMakingTest, &[("provider", &provider_name)])
                };
                let id = job.id();
                card = card.child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .items_center()
                        .child(Spinner::new().xsmall())
                        .child(small(SharedString::from(text)))
                        .child(
                            kit::button(
                                "stop-take-test",
                                tr(bardo, Text::StopTakeWaiting),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, _, cx| this.stop_control(id, cx),
                            )),
                        ),
                );
            }
            Some(job)
                if matches!(job.state(), JobState::Failed | JobState::Cancelled)
                    && performed.test_pending =>
            {
                let reason = job.failure().map_or_else(String::new, |failure| {
                    bardo
                        .text(Text::JobFailureKindName(failure.kind))
                        .into_owned()
                });
                card = card
                    .child(kit::notice(
                        Tone::Info,
                        SharedString::from(if job.state() == JobState::Failed {
                            bardo.text_with(Text::TakeFailed, &[("reason", &reason)])
                        } else {
                            bardo.text_with(
                                Text::TakeStoppedWaiting,
                                &[("provider", &provider_name)],
                            )
                        }),
                        cx,
                    ))
                    .child(
                        h_flex().child(
                            kit::button(
                                "check-take-test",
                                tr(bardo, Text::CheckTakeAgain),
                                kit::Rank::Secondary,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| {
                                    this.performed_action(window, cx, |bardo, id| {
                                        bardo.check_test_again(id)
                                    });
                                },
                            )),
                        ),
                    );
            }
            Some(job) if job.state() == JobState::Failed => {
                let failure = job.failure();
                let text = match failure {
                    Some(failure) if failure.kind == JobFailureKind::Declined => {
                        bardo.text_with(Text::TakeRefused, &[("provider", &provider_name)])
                    }
                    _ => {
                        let reason = failure.map_or_else(String::new, |failure| {
                            bardo
                                .text(Text::JobFailureKindName(failure.kind))
                                .into_owned()
                        });
                        bardo.text_with(Text::TakeFailed, &[("reason", &reason)])
                    }
                };
                card = card
                    .child(kit::notice(Tone::Danger, SharedString::from(text), cx))
                    .children(
                        failure
                            .filter(|failure| failure.detail != bardo_app::TAKE_REFUSED)
                            .map(|failure| {
                                small(SharedString::from(failure.detail.clone())).text_color(muted)
                            }),
                    );
            }
            _ => {}
        }
        let tested = take.and_then(|index| performed.takes.get(index));
        let held = if busy || tested.is_some_and(|view| view.is_busy()) {
            Some(Text::PerformedBusy)
        } else if performed.test_pending {
            Some(Text::PerformedPending)
        } else if tested.is_some_and(|view| view.preflight_holds()) {
            Some(Text::PreflightFailedNote)
        } else if self.capture.editing_prompt.is_some() {
            Some(Text::TakeHeldEditing)
        } else {
            None
        };
        let test_busy = busy.then(|| tr(bardo, Text::PerformedBusy));
        let make = |label: SharedString, primary: bool| {
            let index = take.unwrap_or_default();
            let price = performed
                .test_estimate
                .as_ref()
                .filter(|_| !busy)
                .and_then(|estimate| usual_price(bardo, estimate));
            let asked = match primary {
                true => kit::lead_if(held.is_none(), kit::Lead::NextStep),
                false => kit::Rank::Quiet.into(),
            };
            let button = kit::paid("make-take-test", label, asked, price)
                .held(held.map(|why| tr(bardo, why)));
            button.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.performed_step(
                    index,
                    PerformedStep::Make(TakeStep::Test),
                    BudgetConsent::Ask,
                    window,
                    cx,
                )
            }))
        };
        match &performed.test {
            Some(test) => {
                let approved = test.accepted_at.is_some();
                let position = test.position as usize;
                card = card.child(small(match approved {
                    true => tr(bardo, Text::TestTakeApproved),
                    false => SharedString::from(bardo.text_with(
                        Text::TestTakeReady,
                        &[("seconds", &bardo.seconds(test.duration))],
                    )),
                }));
                if let Some(watching) = self.capture.watching.as_ref().filter(|watching| {
                    watching.take == position && watching.step == Some(TakeStep::Test)
                }) {
                    card = card.child(render_player(bardo, watching, muted));
                }
                let playing = self.capture.watching.as_ref().is_some_and(|watching| {
                    watching.take == position
                        && watching.step == Some(TakeStep::Test)
                        && watching.player.is_playing()
                });
                let again = take.map(|_| make(tr(bardo, Text::MakeTestTakeAgain), false));
                card = card.child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .items_center()
                        .child(
                            kit::button(
                                "play-take-test",
                                tr(
                                    bardo,
                                    if playing {
                                        Text::ControlStopPlaying
                                    } else {
                                        Text::PlayTestTake
                                    },
                                ),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| {
                                    this.toggle_take_result(position, TakeStep::Test, window, cx)
                                },
                            )),
                        )
                        .when(!approved, |row| {
                            row.child(
                                kit::button(
                                    "approve-take-test",
                                    tr(bardo, Text::ApproveTestTake),
                                    kit::lead_if(!busy, kit::Lead::Decision),
                                )
                                .disabled(busy)
                                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.performed_action(window, cx, |bardo, id| {
                                        bardo.approve_take_test(id)
                                    });
                                }))
                                .tip_if("approve-take-test", test_busy.clone()),
                            )
                        })
                        .child(
                            kit::button(
                                "discard-take-test",
                                tr(bardo, Text::DiscardTestTake),
                                kit::Rank::Quiet,
                            )
                            .disabled(busy)
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                let discarded = this.performed_action(window, cx, |bardo, id| {
                                    bardo.discard_take_test(id)
                                });
                                let watching_test =
                                    this.capture.watching.as_ref().is_some_and(|watching| {
                                        watching.step == Some(TakeStep::Test)
                                    });
                                if discarded && watching_test {
                                    this.close_control(usize::MAX, window, cx);
                                }
                            }))
                            .tip_if("discard-take-test", test_busy.clone()),
                        )
                        .children(again),
                );
            }
            None => match take {
                Some(index) => {
                    card = card.child(h_flex().child(make(
                        SharedString::from(
                            bardo.text_with(Text::MakeTestTake, &[("n", &(index + 1).to_string())]),
                        ),
                        true,
                    )));
                }
                None => {
                    card = card.child(small(tr(bardo, Text::TestTakeNone)).text_color(muted));
                }
            },
        }

        if take
            .and_then(|index| performed.takes.get(index))
            .is_some_and(PerformedTakeView::preflight_holds)
        {
            card = card.child(small(tr(bardo, Text::PreflightFailedNote)).text_color(muted));
        }
        if performed.needs_test && !performed.test_to_review() {
            card = card.child(small(tr(bardo, Text::TestTakeNeeded)).text_color(muted));
        }
        if let Some((index, step, ask)) = self
            .capture
            .performed_ask
            .as_ref()
            .filter(|(_, step, _)| *step == PerformedStep::Make(TakeStep::Test))
        {
            card = card.child(self.render_performed_ask(*index, *step, ask, cx));
        }
        card.into_any_element()
    }

    /// A Depth take's set: the room, a scene image or a picture.
    fn render_take_set(
        &self,
        index: usize,
        view: &ControlVideoView,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let muted = cx.theme().muted_foreground;
        let picked = match &view.set {
            TakeSet::Room => 0,
            TakeSet::Image {
                from: SetSource::Scene,
                ..
            } => 1,
            TakeSet::Image {
                from: SetSource::Imported,
                ..
            } => 2,
        };
        let choosing = self.capture.choosing_set.is_some();
        let take_busy = self.take_busy(index);
        let choices = kit::segmented(
            format!("take-set-{index}"),
            [
                kit::Segment::from(tr(bardo, Text::SetRoom)).disabled(take_busy && picked != 0),
                kit::Segment::from(tr(bardo, Text::SetSceneImage)).disabled(take_busy),
                kit::Segment::from(tr(bardo, Text::SetImport)).disabled(choosing || take_busy),
            ],
            Some(picked),
            cx.listener(
                move |this, clicked: &usize, window, cx| match Some(*clicked) {
                    Some(0) => this.set_take_set(index, SetChoice::Room, window, cx),
                    Some(1) => {
                        let open = this
                            .capture
                            .scene_picker
                            .as_ref()
                            .is_some_and(|(take, _)| *take == index);
                        this.capture.scene_picker = if open {
                            None
                        } else {
                            let bardo = this.bardo.read(cx);
                            let scenes = this
                                .project
                                .and_then(|project| bardo.set_scenes(project).ok())
                                .unwrap_or_default();
                            Some((index, scenes))
                        };
                        cx.notify();
                    }
                    Some(2) => this.choose_set_picture(index, cx),
                    _ => {}
                },
            ),
            cx,
        );
        let mut set = v_flex().gap_1().child(
            h_flex()
                .gap_2()
                .flex_wrap()
                .items_center()
                .child(
                    div()
                        .min_w_0()
                        .text_caption()
                        .text_color(muted)
                        .child(tr(bardo, Text::SetLabel)),
                )
                .child(choices),
        );
        if let Some((_, scenes)) = self
            .capture
            .scene_picker
            .as_ref()
            .filter(|(take, _)| *take == index)
        {
            if scenes.is_empty() {
                set = set.child(
                    div()
                        .text_caption()
                        .text_color(muted)
                        .child(tr(bardo, Text::SetNoScenes)),
                );
            } else {
                let mut row = h_flex().gap_1().flex_wrap();
                for scene in scenes {
                    let file = scene.file.clone();
                    row = row.child(
                        kit::button(
                            ("set-scene", scene.number),
                            SharedString::from(bardo.text_with(
                                Text::SetSceneNumber,
                                &[("n", &scene.number.to_string())],
                            )),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.set_take_set(index, SetChoice::Scene(file.clone()), window, cx)
                            },
                        )),
                    );
                }
                set = set.child(row);
            }
        }
        set.into_any_element()
    }

    /// What a take's analysis found, worst first.
    fn render_checks(&self, checks: &TakeChecks, cx: &App) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let frames = checks.frames.to_string();
        let line = |one: Text, many: Text, n: u32| {
            bardo.text_with(
                Text::counted(n, one, many),
                &[("n", &n.to_string()), ("frames", &frames)],
            )
        };
        let mut found = v_flex().gap_1();
        if checks.several_faces > 0 {
            found = found.child(kit::notice(
                Tone::Danger,
                SharedString::from(line(
                    Text::CheckSeveralFacesOne,
                    Text::CheckSeveralFaces,
                    checks.several_faces,
                )),
                cx,
            ));
        }
        let warnings = [
            (Text::CheckNoFace, Text::CheckNoFace, checks.no_face),
            (
                Text::CheckSmallFaceOne,
                Text::CheckSmallFace,
                checks.small_face,
            ),
            (Text::CheckTurnedOne, Text::CheckTurned, checks.turned),
            (
                Text::CheckMaskJumpsOne,
                Text::CheckMaskJumps,
                checks.mask_jumps,
            ),
        ];
        let mut any = checks.several_faces > 0;
        for (one, many, n) in warnings {
            if n > 0 {
                any = true;
                found = found.child(kit::notice(
                    Tone::Warning,
                    SharedString::from(line(one, many, n)),
                    cx,
                ));
            }
        }
        if !any {
            // In a row: a column would stretch the chip into a band.
            let what = div()
                .min_w_0()
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .child(tr(bardo, Text::ChecksPassedWhat));
            found = found.child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .items_center()
                    .child(
                        kit::chip(Tone::Success, tr(bardo, Text::ChecksPassed), cx)
                            .debug_selector(|| "checks-passed".into()),
                    )
                    .child(what),
            );
        }
        found.into_any_element()
    }
}

#[cfg(test)]
#[path = "capture_tests.rs"]
mod tests;
