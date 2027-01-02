//! Scene chat use cases (#368, #369, ADR-0049): the user asks, in their
//! own words, for a change to a scene's image or clip; Claude answers with
//! what it understood (a question, or a proposal of options with the
//! English instruction or motion prompt each would send); applying an
//! option starts a paid job whose result waits for review like every new
//! image and clip.
//!
//! A clip is changed in one of three ways: a new clip from the same image,
//! moved by a rewritten motion prompt, or an image edit reviewed first and
//! a new clip from it once the user uses it (#369); or, where a provider
//! edits clips and takes this one, the clip itself edited (#370). A request
//! about a clip shows Claude three of its frames, taken on this computer.
//!
//! Sending pays for Claude's reply only. The reply is kept on its job from
//! the moment it is paid for until it is saved in the chat (`Kept`), so a
//! cancel or a close never pays for it twice (ADR-0036). One reply is
//! written at a time per scene (`Work::SceneChat`).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use bardo_domain::{
    ApiKey, CHAT_HISTORY_MESSAGES, ChatApplyError, ChatOption, ChatOptionKind, ChatOutcome,
    ChatReply, ChatRequestError, ChatTarget, CostPurpose, GeneratedText, GenerationId, ImageFormat,
    Job, JobFailure, JobFailureKind, JobId, JobKind, JobState, Money, OtherShot, ProfileId,
    ProjectFiles, Proposal, Provider, RenderedPrompt, RepositoryError, SceneChatMessage,
    SceneChatMessageId, SceneChatRepository, ScenePlan, ScenePlanId, ScenePlanRepository,
    SecretStore, Settled, TemplateKind, TemplateValues, TemplateVariable, TemplateVersion,
    TextEffort, TextFormat, TextGenerator, TextImage, TextRequest, UiLanguage, VideoProject,
    VideoProjectId,
};
use bardo_media::MediaEngine;
use serde::{Deserialize, Serialize};

use crate::costs::{BudgetConsent, CostBook, PaidCall, PlannedCall, SpendEstimate};
use crate::jobs::{JobContext, JobHandler, Kept, Work};
use crate::production::StepMakes;
use crate::scene_guides::GuidePrice;
use crate::scenes::{Outgoing, clock, id, images_call, parse, to_json, unexpected};
use crate::{Bardo, KeyState, SceneError, ScriptError, TemplateError, Text};

/// What Claude answers with: a reply for the user, and a question or the
/// options it proposes.
const ANSWER_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "reply": {"type": "string"},
    "kind": {"type": "string", "enum": ["question", "proposal"]},
    "options": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": {
          "kind": {"type": "string", "enum": ["edit_image", "edit_clip", "new_clip", "edit_image_then_clip"]},
          "instruction": {"type": "string"},
          "prompt": {"type": "string"},
          "motion": {"type": "string"}
        },
        "required": ["kind", "instruction", "prompt", "motion"],
        "additionalProperties": false
      }
    },
    "recommended": {"type": "integer"}
  },
  "required": ["reply", "kind", "options", "recommended"],
  "additionalProperties": false
}"#;

#[derive(Deserialize)]
struct Answer {
    reply: String,
    kind: String,
    options: Vec<AnswerOption>,
    recommended: i64,
}

#[derive(Deserialize)]
struct AnswerOption {
    kind: String,
    instruction: String,
    prompt: String,
    #[serde(default)]
    motion: String,
}

/// The longest a reply shown in the chat may be; a longer one is cut.
const MAX_REPLY_CHARS: usize = 1_000;

/// The longest an option's instruction or prompt may be: what the image
/// model is sent, as a scene's prompt may be (`ScenePrompt`).
const MAX_OPTION_CHARS: usize = 4_000;

#[derive(Debug, thiserror::Error)]
pub enum SceneChatError {
    #[error(transparent)]
    Scenes(#[from] SceneError),
    /// The typed request breaks a rule; the chat shows it.
    #[error("invalid request: {0:?}")]
    Invalid(ChatRequestError),
    /// A reply is already being written for this scene.
    #[error("a reply is being written for this scene")]
    Busy,
    /// The scene has no image to adjust yet.
    #[error("the scene has no image to adjust")]
    NoImage,
    /// The scene has no clip to adjust yet (#369).
    #[error("the scene has no clip to adjust")]
    NoClip,
    /// A composed scene's picture never goes to a model (ADR-0040).
    #[error("a composed scene is not adjusted by a model")]
    Composed,
    /// Found media never go to a model that draws (#444).
    #[error("a found scene is not adjusted by a model")]
    Found,
    /// A new image waits for review: applying would throw it away.
    #[error("a new image waits for review")]
    Pending,
    /// A new clip waits for review: a new one would push it out (#369).
    #[error("a new clip waits for review")]
    PendingClip,
    /// A scene of the product in use is animated only once the user
    /// checked its new image against the product: its image is edited in
    /// the image chat, then animated (#369).
    #[error("a scene of the product in use is not edited and animated in one go")]
    ProductScene,
    /// *Change the motion guide* could not start (#645).
    #[error(transparent)]
    Guide(#[from] crate::SceneGuideError),
    /// The scene's clip cannot be edited now (#370): no provider that
    /// edits clips has a key saved, or the clip is too long or of another
    /// shape.
    #[error("the scene's clip cannot be edited")]
    ClipNotEditable,
    #[error(transparent)]
    Apply(#[from] ChatApplyError),
    /// The message is gone: the scenes were planned again.
    #[error("message not found")]
    MessageNotFound,
    #[error("no {0} key saved")]
    MissingKey(Provider),
    /// Sending would reach a budget; the chat asks before sending with
    /// `BudgetConsent::Confirmed`.
    #[error("over budget")]
    OverBudget(SpendEstimate),
    #[error(transparent)]
    Template(#[from] TemplateError),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl SceneChatError {
    /// What the chat says.
    pub fn message(&self) -> Text {
        match self {
            SceneChatError::Scenes(error) => error.message(),
            SceneChatError::Invalid(ChatRequestError::Empty) => Text::SceneChatEmpty,
            SceneChatError::Invalid(ChatRequestError::TooLong) => Text::SceneChatTooLong,
            SceneChatError::Busy => Text::SceneChatBusy,
            SceneChatError::NoImage => Text::SceneChatNoImage,
            SceneChatError::NoClip => Text::SceneChatNoClip,
            SceneChatError::PendingClip => Text::SceneChatPendingClip,
            SceneChatError::ProductScene => Text::SceneChatProductScene,
            SceneChatError::ClipNotEditable => Text::SceneChatClipNotEditable,
            SceneChatError::Composed => Text::SceneChatComposed,
            SceneChatError::Found => Text::SceneChatFound,
            SceneChatError::Pending => Text::SceneChatPending,
            SceneChatError::Apply(ChatApplyError::OutOfDate) => Text::SceneChatOutOfDate,
            SceneChatError::Apply(ChatApplyError::AlreadyUsed) => Text::SceneChatAlreadyUsed,
            SceneChatError::Apply(_) | SceneChatError::MessageNotFound => Text::SceneChatNoOption,
            SceneChatError::MissingKey(_) => Text::SceneChatMissingKey,
            SceneChatError::OverBudget(_) => Text::BudgetReachedTitle,
            SceneChatError::Template(error) => error.message(),
            SceneChatError::Repository(_) => Text::SceneChatNotSaved,
            SceneChatError::Guide(error) => error.message(),
        }
    }

    /// The estimate to ask about, for a request past a budget.
    pub fn over_budget(&self) -> Option<&SpendEstimate> {
        match self {
            SceneChatError::OverBudget(estimate)
            | SceneChatError::Guide(crate::SceneGuideError::OverBudget(estimate))
            | SceneChatError::Scenes(SceneError::OverBudget(estimate)) => Some(estimate),
            _ => None,
        }
    }
}

/// Whether a scene's chat takes requests now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatAvailability {
    Open,
    /// It has no image yet.
    NoImage,
    /// It has no clip yet, nor a motion guide: its clip takes no request
    /// (#369, #645).
    NoClip,
    /// Bardo composes its picture (ADR-0040).
    Composed,
    /// It shows found media, which never go to a model that draws (#444).
    Found,
    /// The plan is out of date (#262): nothing paid is made for it.
    OutOfDate,
}

/// Where an applied option stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppliedState {
    /// Its image edit is queued or drawing.
    Working,
    /// The new image waits for review.
    Review,
    /// Its clip is queued or being made (#369).
    Animating,
    /// The new clip waits for review (#369).
    ClipReview,
    /// *Change the motion guide*: the changed guide waits for approval
    /// (#645).
    GuideReview,
    /// *Change the motion guide*: the user approved the changed guide.
    GuideApproved,
    Used,
    Kept,
    /// *Edit the image, then a new clip*: the new image is used, and its
    /// clip could not start.
    ImageOnly,
    /// Its job failed or was cancelled, with why when it said.
    Failed(Option<JobFailure>),
    /// Its job ended and the image it made is not waiting: another drawing
    /// took its place, or it drew nothing.
    Ended,
}

/// One message of the chat, as the screen shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatLine {
    pub message: SceneChatMessage,
    /// Where the option the user applied stands.
    pub applied: Option<AppliedState>,
    /// Who wrote a reply, as Costs recorded its job; `None` for a request,
    /// and for a reply with no record left.
    pub by: Option<bardo_domain::TextProvider>,
    /// Whether its options still apply: proposed for the scene's current
    /// image (and clip), and not used already.
    pub applies: bool,
}

/// A scene's chat.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneChatView {
    pub scene: usize,
    pub lines: Vec<ChatLine>,
    /// The latest scene chat job of this scene: a reply on its way, or why
    /// the last one failed.
    pub job: Option<Job>,
    pub availability: ChatAvailability,
    /// Whether its clip takes requests now (#369): `NoClip` until it has
    /// one, else as `availability`.
    pub clip_availability: ChatAvailability,
    /// What sending a request costs: Claude's reply.
    pub send_estimate: SpendEstimate,
    /// What applying *Edit this image* costs.
    pub edit_estimate: SpendEstimate,
    /// What applying *New clip* costs: one clip with the scene's model;
    /// `None` when no model is offered for it.
    pub clip_estimate: Option<SpendEstimate>,
    /// What applying *Edit the image, then a new clip* costs: the edit
    /// and the clip; `None` when no model is offered for the clip.
    pub edit_then_clip_estimate: Option<SpendEstimate>,
    /// What applying *Edit this clip* costs (#370): the clip's seconds at
    /// the editing model's rate; `None` when the clip cannot be edited.
    pub edit_clip_estimate: Option<SpendEstimate>,
    /// What applying *Change the motion guide* costs (#645): writing and
    /// checking it again (the drawing is free); `None` when the scene has
    /// no guide.
    pub guide_estimate: Option<SpendEstimate>,
    /// What that usually costs, when its estimate is the most: a checker
    /// apart from the writer may ask for a correction (#788).
    pub guide_usual: Option<bardo_domain::Money>,
    /// The template version the next reply is written with.
    pub template: u32,
}

impl SceneChatView {
    /// What applying an option of `kind` costs; `None` when it cannot be
    /// priced (no video model offered for the scene).
    pub fn option_estimate(&self, kind: ChatOptionKind) -> Option<&SpendEstimate> {
        match kind {
            ChatOptionKind::EditImage => Some(&self.edit_estimate),
            ChatOptionKind::EditClip => self.edit_clip_estimate.as_ref(),
            ChatOptionKind::NewClip => self.clip_estimate.as_ref(),
            ChatOptionKind::EditImageThenClip => self.edit_then_clip_estimate.as_ref(),
            ChatOptionKind::ChangeGuide => self.guide_estimate.as_ref(),
        }
    }

    /// What applying an option of `kind` usually costs, when its estimate
    /// is the most it can cost.
    pub fn option_usual(&self, kind: ChatOptionKind) -> Option<bardo_domain::Money> {
        self.guide_usual
            .filter(|_| kind == ChatOptionKind::ChangeGuide)
    }

    /// Whether requests about `target` are taken now.
    pub fn takes(&self, target: ChatTarget) -> bool {
        match target {
            ChatTarget::Image => self.availability == ChatAvailability::Open,
            ChatTarget::Clip => self.clip_availability == ChatAvailability::Open,
        }
    }

    /// Whether a reply is on its way.
    pub fn is_answering(&self) -> bool {
        self.job.as_ref().is_some_and(|job| job.state().is_active())
    }

    /// Whether the last reply was cancelled before it came.
    pub fn cancelled(&self) -> bool {
        self.job.as_ref().is_some_and(|job| {
            matches!(job.state(), JobState::Cancelled)
                && !self
                    .lines
                    .iter()
                    .any(|line| !line.message.is_request() && line.message.job == Some(job.id()))
        })
    }

    /// Why the last reply did not come, when it failed and nothing came
    /// after.
    pub fn failure(&self) -> Option<&JobFailure> {
        self.job
            .as_ref()
            .filter(|job| matches!(job.state(), JobState::Failed))
            .and_then(|job| job.failure())
            .filter(|_| {
                // A request answered after the failed job (a retry) is not
                // failed any more.
                let job = self.job.as_ref().map(Job::id);
                !self
                    .lines
                    .iter()
                    .any(|line| !line.message.is_request() && line.message.job == job)
            })
    }
}

/// The scene chat job's payload: the request it answers, and the template
/// filled when the request was sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ChatPayload {
    project: String,
    plan: String,
    scene: usize,
    request: String,
    /// The scene's image and image prompt the request was sent about.
    image: String,
    scene_prompt: String,
    /// What the request is about; its image when missing (#368).
    #[serde(default = "image_target")]
    target: String,
    /// For a request about the clip (#369): the clip and the motion
    /// prompt it was sent about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    clip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    motion_prompt: Option<String>,
    /// Whether *Edit this clip* was offered with the request (#370).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    edit_clip: bool,
    /// For a request about the clip of a scene with a motion guide
    /// (#645): the guide's fingerprint, which *Change the motion guide*
    /// is proposed for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    guide: Option<String>,
    template: String,
    template_number: u32,
    instructions: String,
    prompt: String,
}

fn image_target() -> String {
    ChatTarget::Image.code().to_owned()
}

/// The Claude call of a reply.
pub(crate) fn chat_call() -> PlannedCall {
    PlannedCall::new(Provider::Claude, CostPurpose::SceneChat, 1)
}

/// The language a reply is written in.
pub(crate) fn language_name(language: UiLanguage) -> &'static str {
    match language {
        UiLanguage::PtBr => "Brazilian Portuguese",
        UiLanguage::EnUs => "American English",
    }
}

/// The scene, as Claude reads it; for a request about its clip, `clip`
/// names the clip's video model and length.
fn scene_text(plan: &ScenePlan, index: usize, clip: Option<&str>) -> Result<String, SceneError> {
    let scene = plan.scene(index)?;
    let mut text = format!(
        "Scene {} of {}, from {} to {}.\nNarration over it: {}\nImage prompt: {}",
        index + 1,
        plan.scenes().len(),
        clock(scene.start),
        clock(scene.end),
        scene.text.trim(),
        scene.prompt().as_str(),
    );
    if let Some(place) = plan
        .scene_place(index)
        .and_then(|place| plan.place(place).ok())
    {
        text.push_str(&format!("\nPlace: {}", place.setting()));
    }
    let people: Vec<String> = plan
        .scene_cast(index)
        .into_iter()
        .filter_map(|member| plan.cast_member(member).ok())
        .map(|member| format!("- {}: {}", member.name, member.description().as_str()))
        .collect();
    if !people.is_empty() {
        text.push_str("\nPeople in it:\n");
        text.push_str(&people.join("\n"));
    }
    if let Some(clip) = clip {
        text.push_str(&format!(
            "\nMotion prompt (what moves its clip): {}\nIts clip: {clip}",
            scene.motion_prompt().as_str()
        ));
    }
    if let Some(guide) = scene.motion_guide() {
        text.push_str(&guide_text(guide));
    }
    Ok(text)
}

/// The scene's motion guide, as Claude reads it (#645): its shots and
/// whether it is approved. Its contact sheet comes as the last picture.
fn guide_text(guide: &bardo_domain::SceneGuide) -> String {
    let shots: Vec<String> = bardo_domain::MotionGuide::parse(&guide.guide)
        .map(|read| {
            bardo_domain::guide_shot_spans(&read)
                .into_iter()
                .map(|span| {
                    format!(
                        "- {} ({:.1}-{:.1} s)",
                        span.name,
                        span.from_ms as f64 / 1000.0,
                        span.to_ms as f64 / 1000.0
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    format!(
        "\nIts motion guide ({}; a greybox clip that sets the camera, lens, framing and the \
         timing of the shots for its clip; its contact sheet, the first frame of each shot, is \
         the last attached picture), shots:\n{}",
        if guide.approved {
            "approved"
        } else {
            "waiting for the user's approval"
        },
        shots.join("\n")
    )
}

/// The chat's last messages, oldest first, as Claude reads them.
fn history_text(messages: &[SceneChatMessage]) -> String {
    let recent = &messages[messages.len().saturating_sub(CHAT_HISTORY_MESSAGES)..];
    if recent.is_empty() {
        return "none yet".to_owned();
    }
    recent
        .iter()
        .map(|message| {
            let who = if message.is_request() { "User" } else { "You" };
            let mut line = format!("{who}: {}", message.text);
            if let Some(applied) = message.applied() {
                let outcome = match applied.outcome {
                    Some(ChatOutcome::Used) => "the user applied it and used the result",
                    Some(ChatOutcome::Kept) => "the user applied it and kept what the scene had",
                    Some(ChatOutcome::ImageOnly) => {
                        "the user applied it and used the new image; its clip did not start"
                    }
                    None => "the user applied it",
                };
                line.push_str(&format!(" ({outcome})"));
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The prices of a request's options, as the chat shows them.
struct OptionPrices {
    edit: String,
    /// `None` when no video model is offered for the scene's clip.
    clip: Option<String>,
    edit_then_clip: Option<String>,
    /// `None` when the clip cannot be edited (#370).
    edit_clip: Option<String>,
    /// `None` when the scene has no motion guide (#645).
    guide: Option<String>,
}

/// The options a request about `target` may be answered with, each with
/// its price; for the clip, `reference` says whether the scene's image is
/// a reference shot for other scenes of its place (#258).
fn options_text(
    target: ChatTarget,
    prices: &OptionPrices,
    reference: bool,
    product: bool,
    has_clip: bool,
) -> String {
    // The scene's motion guide (#645): changed with any clip option, or
    // alone while the scene has no clip.
    let guide = prices.guide.as_ref().map(|price| {
        format!(
            "- `change_guide` (Change the motion guide, {price}): the text model writes the \
             scene's motion guide again with the change in `instruction` (camera position, \
             move or lens, framing, the shots and their timing), keeping the rest; Bardo draws \
             it again on this computer, free, and it waits for the user's approval before any \
             clip uses it. `instruction` is in English and says only what changes. Fits changes \
             to the camera and to the timing of the shots. Leave `prompt` and `motion` empty."
        )
    });
    if target == ChatTarget::Clip && !has_clip {
        return match guide {
            Some(guide) => format!(
                "{guide}\n\
                 The scene has no clip yet: offer only `change_guide`, or ask a question."
            ),
            None => "The scene has no clip yet: ask a question.".to_owned(),
        };
    }
    let guide = guide.map_or_else(String::new, |guide| {
        format!(
            "\n{guide}\nRecommend `change_guide` for a change to the camera or the timing \
             while the guide is the clip's plan."
        )
    });
    let text = match target {
        ChatTarget::Image => format!(
            "- `edit_image` (Edit this image, {}): the image model changes the current image as \
             the instruction says and keeps the rest. Fits any change to what the picture shows: \
             a color, an object, a person's expression or clothes, the light, a detail. Leave \
             `motion` empty.",
            prices.edit
        ),
        ChatTarget::Clip => {
            let unpriced = || "price not known".to_owned();
            let clip = prices.clip.clone().unwrap_or_else(unpriced);
            let both = prices.edit_then_clip.clone().unwrap_or_else(unpriced);
            let new_clip = format!(
                "- `new_clip` (New clip, {clip}): a new clip from the same image, moved by \
                 `motion`: the scene's motion prompt rewritten with the change, everything else \
                 kept. Fits changes to movement and camera: speed, direction, what moves, how \
                 the camera goes. Leave `instruction` and `prompt` empty."
            );
            if product {
                // Its new image is checked against the product before it
                // is animated: the image is changed in the image chat.
                return format!(
                    "{new_clip}\n\
                     This scene shows the product in use: a change to how things look is made \
                     in the image chat, where the new image is checked against the product, \
                     not here. Offer only `new_clip`{}, or ask a question that says so.{guide}",
                    if guide.is_empty() {
                        ""
                    } else {
                        " or `change_guide`"
                    }
                );
            }
            let edit_clip = prices.edit_clip.as_ref().map(|price| {
                format!(
                    "- `edit_clip` (Edit this clip, {price}): the video model changes the current \
                     clip itself as `instruction` says and keeps its motion, its timing and \
                     everything else; the scene's image stays as it is. `instruction` is in \
                     English, short and plain (\"Make the coffee cup on the table white.\"), \
                     since simple edits work best. Fits changes to how things look in the clip: \
                     a color, an object, clothes, the light. Leave `prompt` and `motion` empty.\n"
                )
            });
            let held = match (reference, edit_clip.is_some()) {
                (true, _) => {
                    "This scene's image IS a reference shot: other scenes of the same place are \
                     drawn from it, so a change to how things look should be made in the image \
                     too. Recommend `edit_image_then_clip` for any change to how things look."
                }
                (false, true) => {
                    "This scene's image is not a reference shot for other scenes. Recommend \
                     `edit_clip` for changes to how things look."
                }
                (false, false) => "This scene's image is not a reference shot for other scenes.",
            };
            format!(
                "{}{new_clip}\n\
                 - `edit_image_then_clip` (Edit the image, then a new clip, {both}): the image \
                 model first changes the scene's image as `instruction` says (with `prompt`, the \
                 image prompt rewritten); the user reviews the new image, and only once they \
                 use it is a new clip made from it, moved by `motion` (empty keeps the scene's \
                 motion prompt). Fits changes to how things look: a color, an object, clothes, \
                 the light.\n\
                 {held} Recommend `new_clip` for changes to movement or camera.",
                edit_clip.unwrap_or_default()
            )
        }
    };
    match target {
        ChatTarget::Image => text,
        ChatTarget::Clip => format!("{text}{guide}"),
    }
}

/// Whether scene `index`'s image is a reference shot for other scenes of
/// its place (#258): another scene's image request takes it as the place
/// or as what it continues from.
fn is_reference_shot(plan: &ScenePlan, index: usize, style: &bardo_domain::VideoLook) -> bool {
    (0..plan.scenes().len())
        .filter(|&other| other != index)
        .any(|other| {
            plan.reference_shots(other, style)
                .into_iter()
                .any(|(shot, kind)| {
                    shot == index && matches!(kind, OtherShot::SamePlace | OtherShot::Before)
                })
        })
}

/// The project's image `file` as Claude takes it: a JPEG small copy when
/// it is large, as the image requests send it.
fn chat_image(
    files: &dyn ProjectFiles,
    media: &dyn MediaEngine,
    project: VideoProjectId,
    file: &str,
) -> Result<TextImage, JobFailure> {
    match crate::scenes::small_copy(files, media, project, file) {
        Outgoing::Copy(bytes) => {
            return Ok(TextImage {
                bytes,
                format: ImageFormat::Jpeg,
                label: None,
            });
        }
        Outgoing::AsSaved => {}
        Outgoing::Withheld => {
            return Err(JobFailure::new(
                JobFailureKind::Files,
                "the scene's image may say where it was taken, and will not be rewritten",
            ));
        }
    }
    let format = crate::scenes::saved_format(file).ok_or_else(|| {
        JobFailure::new(
            JobFailureKind::Files,
            "the scene's image is not one Bardo saved",
        )
    })?;
    let bytes = files.read(project, file).map_err(|error| {
        JobFailure::new(
            JobFailureKind::Files,
            format!("the scene's image will not read: {error}"),
        )
    })?;
    Ok(TextImage {
        bytes,
        format,
        label: None,
    })
}

/// The most bytes a clip frame sent to Claude may take.
const MAX_FRAME_BYTES: u64 = 400 * 1024;

/// How far before a clip's end its last frame is taken: the very end may
/// hold no picture.
const LAST_FRAME_MARGIN: Duration = Duration::from_millis(100);

/// The first, middle and last frames of the project's clip `file`, `length`
/// long, as JPEGs taken by the media sidecar: nothing is paid for them.
/// Empty when the clip file is gone or no frame will come out: Claude then
/// sees the scene's image only.
fn clip_frames(
    files: &dyn ProjectFiles,
    media: &dyn MediaEngine,
    project: VideoProjectId,
    file: &str,
    length: Duration,
) -> Vec<TextImage> {
    if !files.exists(project, file) {
        return Vec::new();
    }
    let Ok(folder) = tempfile::Builder::new().prefix("bardo-chat-").tempdir() else {
        return Vec::new();
    };
    let source = files.path(project, file);
    let last = length.saturating_sub(LAST_FRAME_MARGIN);
    // A frame that will not come out is left out: the others still show
    // the clip (a file a little shorter than asked loses its last one).
    [Duration::ZERO, length / 2, last]
        .into_iter()
        .enumerate()
        .filter_map(|(n, at)| {
            let destination = folder.path().join(format!("frame-{n}.jpg"));
            media
                .frame_picture(&source, at, &destination, MAX_FRAME_BYTES)
                .ok()?;
            let bytes = std::fs::read(&destination).ok()?;
            Some(TextImage {
                bytes,
                format: ImageFormat::Jpeg,
                label: None,
            })
        })
        .collect()
}

/// Cuts `text` to `max` characters.
fn cut(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect()
}

/// What a request was asked about: the scene's image and its prompt, and
/// for a request about the clip, the clip and its motion prompt.
struct AskedAbout<'a> {
    image: GenerationId,
    /// The scene shows the product in use.
    product: bool,
    prompt: &'a str,
    clip: Option<(GenerationId, &'a str)>,
    /// *Edit this clip* was offered (#370).
    edit_clip: bool,
    /// What the request is about: a request about the clip of a scene
    /// that has only its motion guide has no clip (#645).
    target: ChatTarget,
    /// The motion guide's fingerprint, when the scene had one (#645).
    guide: Option<&'a str>,
}

impl AskedAbout<'_> {
    fn target(&self) -> ChatTarget {
        self.target
    }
}

/// The reply Claude's answer makes for what the request `asked` about.
/// Options for another target than the request's are left out.
fn reply_of(
    text: &str,
    by: Provider,
    asked: &AskedAbout,
) -> Result<(String, ChatReply), JobFailure> {
    let unusable = |why: String| {
        crate::text_choice::unusable(Some(by), format!("the reply is not usable ({why})"))
    };
    let answer: Answer = serde_json::from_str(text).map_err(|error| unusable(error.to_string()))?;
    let reply_text = cut(&answer.reply, MAX_REPLY_CHARS);
    if reply_text.is_empty() {
        return Err(unusable("it says nothing".to_owned()));
    }
    let reply = match answer.kind.as_str() {
        "question" => ChatReply::Question,
        "proposal" => {
            let mut options: Vec<ChatOption> = Vec::new();
            let mut recommended = 0;
            for (index, option) in answer.options.iter().enumerate() {
                let kind = ChatOptionKind::from_code(&option.kind)
                    .ok_or_else(|| unusable(format!("unknown option {}", option.kind)))?;
                // A way the request's target does not offer is left out,
                // as is the two-step one for a scene of the product in use:
                // its new image is checked before it is animated.
                if kind.target() != asked.target()
                    || (asked.product && kind == ChatOptionKind::EditImageThenClip)
                    || (kind == ChatOptionKind::EditClip && (asked.product || !asked.edit_clip))
                    // A guide is changed only when the scene has one, and a
                    // clip made or edited only when it has a clip.
                    || (kind.changes_guide() && asked.guide.is_none())
                    || (kind.makes_clip() && asked.clip.is_none())
                {
                    continue;
                }
                // One option per way: a second one of a kind already
                // offered is left out rather than failing a paid reply,
                // and recommending it recommends the first.
                let at = match options.iter().position(|kept| kept.kind == kind) {
                    Some(at) => at,
                    None => {
                        let option = ChatOption {
                            kind,
                            instruction: cut(&option.instruction, MAX_OPTION_CHARS),
                            // A clip edit and a guide change send their
                            // instruction only.
                            prompt: match kind {
                                ChatOptionKind::EditClip | ChatOptionKind::ChangeGuide => {
                                    String::new()
                                }
                                _ => cut(&option.prompt, MAX_OPTION_CHARS),
                            },
                            motion: match kind {
                                ChatOptionKind::NewClip | ChatOptionKind::EditImageThenClip => {
                                    cut(&option.motion, MAX_OPTION_CHARS)
                                }
                                ChatOptionKind::EditImage
                                | ChatOptionKind::EditClip
                                | ChatOptionKind::ChangeGuide => String::new(),
                            },
                        };
                        // One missing the text it sends is left out too,
                        // rather than failing the others of a paid reply.
                        if !option.is_complete() {
                            continue;
                        }
                        options.push(option);
                        options.len() - 1
                    }
                };
                if usize::try_from(answer.recommended).ok() == Some(index) {
                    recommended = at;
                }
            }
            let proposal = Proposal::new(options, recommended, asked.image)
                .map_err(|error| unusable(error.to_string()))?
                .with_prompt(asked.prompt);
            let proposal = match asked.clip {
                Some((clip, motion)) => proposal.for_clip(clip, motion),
                None => proposal,
            };
            ChatReply::Proposal(match asked.guide {
                Some(guide) => proposal.for_guide(guide),
                None => proposal,
            })
        }
        other => return Err(unusable(format!("unknown kind {other}"))),
    };
    Ok((reply_text, reply))
}

/// Runs scene chat jobs.
pub(crate) struct SceneChatHandler {
    pub(crate) owner: ProfileId,
    pub(crate) plans: Arc<dyn ScenePlanRepository>,
    pub(crate) chats: Arc<dyn SceneChatRepository>,
    pub(crate) files: Arc<dyn ProjectFiles>,
    /// Makes the small copy of a large image sent to Claude.
    pub(crate) media: Arc<dyn MediaEngine>,
    pub(crate) text: Arc<dyn TextGenerator>,
    pub(crate) secrets: Arc<dyn SecretStore>,
    pub(crate) costs: CostBook,
}

impl JobHandler for SceneChatHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let payload: ChatPayload = parse(payload)?;
        let project: VideoProjectId = id(&payload.project)?;
        let plan_id: ScenePlanId = id(&payload.plan)?;
        // An earlier run may have saved the reply and stopped before the
        // queue recorded the job as done.
        let chat = self
            .chats
            .scene_chat(plan_id, payload.scene)
            .map_err(unexpected)?;
        if chat
            .iter()
            .any(|message| !message.is_request() && message.job == Some(cx.id()))
        {
            Kept::settle(cx);
            return Ok(());
        }
        // The scenes were planned again: the request went with them.
        let Some(plan) = self
            .plans
            .scene_plan(project)
            .map_err(unexpected)?
            .filter(|plan| plan.id == plan_id)
        else {
            Kept::settle(cx);
            return Ok(());
        };
        let asked_about: GenerationId = id(&payload.image)?;
        let asked_clip: Option<GenerationId> = match &payload.clip {
            Some(clip) => Some(id(clip)?),
            None => None,
        };
        let generated = match Kept::answer(cx) {
            // Paid for and recorded when it arrived, about the image the
            // request was sent about.
            Some(answer) => answer,
            None => {
                // The request is about the image the user saw: another one
                // since is not what they asked about.
                let Some(image) = plan
                    .scene(payload.scene)
                    .ok()
                    .and_then(|scene| scene.image().cloned())
                    .filter(|image| image.generation.id == asked_about)
                else {
                    Kept::settle(cx);
                    return Err(JobFailure::new(
                        JobFailureKind::Unexpected,
                        "the scene's image changed since the request was sent; send it again",
                    ));
                };
                // Nor is a request about the clip about another clip.
                let clip = match asked_clip {
                    None => None,
                    Some(asked) => {
                        let Some(clip) = plan
                            .scene(payload.scene)
                            .ok()
                            .and_then(|scene| scene.clip().cloned())
                            .filter(|clip| clip.generation.id == asked)
                        else {
                            Kept::settle(cx);
                            return Err(JobFailure::new(
                                JobFailureKind::Unexpected,
                                "the scene's clip changed since the request was sent; send it again",
                            ));
                        };
                        Some(clip)
                    }
                };
                let mut pictures = vec![chat_image(
                    self.files.as_ref(),
                    self.media.as_ref(),
                    project,
                    &image.file,
                )?];
                if let Some(clip) = clip {
                    pictures.extend(clip_frames(
                        self.files.as_ref(),
                        self.media.as_ref(),
                        project,
                        &clip.file,
                        clip.recorded(),
                    ));
                }
                // The guide's contact sheet, last, as the scene text says
                // (#645); one that will not read is left out.
                if let Some(sheet) = payload.guide.as_ref().and_then(|_| {
                    let guide = plan.scene(payload.scene).ok()?.motion_guide()?;
                    let bytes = self.files.read(project, &guide.sheet).ok()?;
                    Some(TextImage {
                        bytes,
                        format: ImageFormat::Png,
                        label: None,
                    })
                }) {
                    pictures.push(sheet);
                }
                match self.ask(&payload, project, pictures, cx)? {
                    Some(generated) => generated,
                    // Stopped before anything was sent.
                    None => return Ok(()),
                }
            }
        };
        // A reply that arrived as the job was cancelled is paid for: it is
        // shown all the same.
        let asked = AskedAbout {
            image: asked_about,
            product: plan
                .scene(payload.scene)
                .is_ok_and(|scene| scene.shows_product_in_use()),
            prompt: &payload.scene_prompt,
            clip: asked_clip
                .map(|clip| (clip, payload.motion_prompt.as_deref().unwrap_or_default())),
            edit_clip: payload.edit_clip,
            target: ChatTarget::from_code(&payload.target).unwrap_or(ChatTarget::Image),
            guide: payload.guide.as_deref(),
        };
        let (text, reply) = match reply_of(&generated.text, generated.provider, &asked) {
            Ok(reply) => reply,
            Err(failure) => {
                // Asked again on a retry rather than failing on it for good.
                Kept::settle(cx);
                return Err(failure);
            }
        };
        let message = SceneChatMessage::reply(
            plan_id,
            payload.scene,
            &text,
            reply,
            cx.id(),
            bardo_domain::now(),
        );
        self.chats.save_chat_message(&message).map_err(unexpected)?;
        Kept::settle(cx);
        Ok(())
    }
}

impl SceneChatHandler {
    fn key(&self) -> Result<ApiKey, JobFailure> {
        self.secrets
            .get(self.owner, Provider::Claude)
            .map_err(|e| JobFailure::unexpected(format!("could not read the key: {e}")))?
            .ok_or_else(|| {
                JobFailure::new(
                    JobFailureKind::MissingKey,
                    "no key is saved for the text provider",
                )
            })
    }

    /// Sends the request to Claude with the scene's image and waits for
    /// the answer, given up as soon as the job is cancelled. The answer is
    /// recorded in Costs and kept on the job before anything is made of
    /// it. `None` when the job was told to stop before anything was sent.
    fn ask(
        &self,
        payload: &ChatPayload,
        project: VideoProjectId,
        pictures: Vec<TextImage>,
        cx: &mut JobContext,
    ) -> Result<Option<GeneratedText>, JobFailure> {
        let key = self.key()?;
        if cx.should_stop() {
            return Ok(None);
        }
        let request = TextRequest {
            model: bardo_domain::TextModel::Main,
            effort: TextEffort::Everyday,
            answer_tokens: None,
            instructions: payload.instructions.clone(),
            prompt: payload.prompt.clone(),
            images: pictures,
            format: TextFormat::Json {
                schema: ANSWER_SCHEMA.to_owned(),
            },
        };
        let paid_call = PlannedCall::text(CostPurpose::SceneChat, &request);
        let generated = {
            let _paying = self
                .costs
                .paying_for_project(cx.id(), &paid_call, project)?;
            self.text
                .generate_until(&key, &request, &cx.stop())
                .map_err(|failure| {
                    // An answer that was lost or cut may still have been billed.
                    self.costs.record_failed_for_project(
                        &failure,
                        &paid_call,
                        Some(cx.id()),
                        project,
                    );
                    JobFailure::new(
                        failure.kind.into(),
                        crate::text_choice::failed_detail(&failure),
                    )
                })
        }?;
        self.costs.record_for_project(
            PaidCall {
                provider: generated.provider,
                model: &generated.model,
                purpose: CostPurpose::SceneChat,
                usage: generated.usage.into(),
                job: Some(cx.id()),
                reported: None,
            },
            project,
        );
        Kept::keep(cx, &generated);
        Ok(Some(generated))
    }
}

impl Bardo {
    /// Scene `scene`'s chat jobs for plan `plan`: those of a plan replaced
    /// since answer nothing shown now.
    fn chat_jobs(&self, project: VideoProjectId, plan: ScenePlanId, scene: usize) -> Vec<Job> {
        let work = Work::SceneChat {
            project: project.to_string(),
            scene,
        };
        let plan = plan.to_string();
        self.jobs()
            .into_iter()
            .filter(|job| Work::of(job).as_ref() == Some(&work))
            .filter(|job| {
                serde_json::from_str::<ChatPayload>(job.payload())
                    .is_ok_and(|payload| payload.plan == plan)
            })
            .collect()
    }

    /// The paid calls of an image edit of scene `index`: the edit, and the
    /// portraits and world pictures drawing it draws first, as *Draw
    /// again* counts them.
    fn edit_calls(
        &self,
        project: &VideoProject,
        plan: &ScenePlan,
        index: usize,
    ) -> Result<Vec<PlannedCall>, SceneChatError> {
        let style = &self.video_look(project)?;
        let look = self.world_book.look_of(project, style);
        let first = plan.missing_portraits(&[index], style).len()
            + self.world_book.missing_pictures(plan, &[index], &look);
        let picture = self.estimate_picture_model(Some(project.id));
        let mut calls = vec![images_call(&picture, 1 + first)];
        // And the check that follows it by itself (#791).
        calls.extend(self.picture_review_ahead(project, 1)?);
        Ok(calls)
    }

    /// The prices of scene `index`'s options: *Edit this image*, *New
    /// clip* and *Edit the image, then a new clip* (the last two `None`
    /// when no video model is offered for the scene).
    fn option_estimates(
        &self,
        project: &VideoProject,
        plan: &ScenePlan,
        index: usize,
    ) -> Result<(SpendEstimate, Option<SpendEstimate>, Option<SpendEstimate>), SceneChatError> {
        let edit = self.edit_calls(project, plan, index)?;
        // And the check that follows a new clip by itself (#792).
        let check = self.clip_review_ahead(project, 1)?;
        let clip: Option<Vec<PlannedCall>> = self
            .scene_clip_call(project, plan, index)?
            .map(|clip| [clip].into_iter().chain(check).collect());
        Ok((
            self.estimate(&edit)?,
            match &clip {
                Some(clip) => Some(self.estimate(clip)?),
                None => None,
            },
            match clip {
                Some(clip) => {
                    let both: Vec<PlannedCall> = edit.into_iter().chain(clip).collect();
                    Some(self.estimate(&both)?)
                }
                None => None,
            },
        ))
    }

    /// What *Edit this clip* costs for scene `index` (#370); `None` when
    /// its clip cannot be edited, or shows the product in use (its look is
    /// changed in the image chat, where it is checked).
    fn edit_clip_estimate(
        &self,
        project: &VideoProject,
        plan: &ScenePlan,
        index: usize,
    ) -> Result<Option<SpendEstimate>, SceneChatError> {
        if plan
            .scene(index)
            .is_ok_and(|scene| scene.shows_product_in_use())
        {
            return Ok(None);
        }
        match self.clip_edit_plan(project, plan, index)? {
            Some(edit) => {
                let mut calls = vec![edit.call];
                calls.extend(self.clip_review_ahead(project, 1)?);
                Ok(Some(self.estimate(&calls)?))
            }
            None => Ok(None),
        }
    }

    /// What *Change the motion guide* costs for scene `index` (#645);
    /// `None` when it has no guide.
    fn chat_guide_price(
        &self,
        plan: &ScenePlan,
        index: usize,
    ) -> Result<Option<GuidePrice>, SceneChatError> {
        let has_guide = plan
            .scene(index)
            .is_ok_and(|scene| scene.motion_guide().is_some());
        match has_guide {
            true => Ok(Some(self.guide_price()?)),
            false => Ok(None),
        }
    }

    pub(crate) fn chat_availability(&self, plan: &ScenePlan, index: usize) -> ChatAvailability {
        let Ok(scene) = plan.scene(index) else {
            return ChatAvailability::NoImage;
        };
        if scene.is_found() {
            ChatAvailability::Found
        } else if scene.shows_composed_shot()
            || scene.is_composed_scene()
            || scene.is_custom_scene()
            || scene.is_three_d_scene()
        {
            // Drawn by Bardo: no chat proposes a new picture for it (#472),
            // nor for a custom scene, which takes change notes (#741), nor
            // for a 3D one, which has a form (#735).
            ChatAvailability::Composed
        } else if self.scenes_current(plan).is_err() {
            ChatAvailability::OutOfDate
        } else if scene.image().is_none() {
            ChatAvailability::NoImage
        } else {
            ChatAvailability::Open
        }
    }

    /// Whether scene `index`'s clip takes requests: as its image does,
    /// once it has a clip (#369) or a motion guide to change (#645).
    fn clip_chat_availability(&self, plan: &ScenePlan, index: usize) -> ChatAvailability {
        match plan.scene(index) {
            Ok(scene)
                if scene.clip().is_none()
                    && scene.motion_guide().is_none()
                    && !scene.is_undrawn() =>
            {
                ChatAvailability::NoClip
            }
            _ => self.chat_availability(plan, index),
        }
    }

    /// Why scene `index` takes no request about `target` now, as an error.
    fn chat_open(
        &self,
        plan: &ScenePlan,
        index: usize,
        target: ChatTarget,
    ) -> Result<(), SceneChatError> {
        plan.scene(index).map_err(SceneError::from)?;
        let availability = match target {
            ChatTarget::Image => self.chat_availability(plan, index),
            ChatTarget::Clip => self.clip_chat_availability(plan, index),
        };
        match availability {
            ChatAvailability::Open => Ok(()),
            ChatAvailability::NoImage => Err(SceneChatError::NoImage),
            ChatAvailability::NoClip => Err(SceneChatError::NoClip),
            ChatAvailability::Composed => Err(SceneChatError::Composed),
            ChatAvailability::Found => Err(SceneChatError::Found),
            ChatAvailability::OutOfDate => Err(SceneError::PlanOutOfDate.into()),
        }
    }

    /// The scene chat template filled for a request of scene `index`
    /// about `target`.
    fn render_chat(
        &self,
        project: &VideoProject,
        plan: &ScenePlan,
        index: usize,
        target: ChatTarget,
        template: &TemplateVersion,
        request: &str,
    ) -> Result<RenderedPrompt, SceneChatError> {
        let mut values: TemplateValues =
            self.script_values(project).map_err(|error| match error {
                ScriptError::Repository(error) => SceneChatError::Repository(error),
                ScriptError::Template(error) => SceneChatError::Template(error),
                _ => SceneChatError::Scenes(SceneError::ProjectNotFound),
            })?;
        let chat = self.scene_chats.scene_chat(plan.id, index)?;
        let (edit, clip, both) = self.option_estimates(project, plan, index)?;
        let edit_clip = match target {
            ChatTarget::Image => None,
            ChatTarget::Clip => self.edit_clip_estimate(project, plan, index)?,
        };
        let guide = match target {
            ChatTarget::Image => None,
            ChatTarget::Clip => self.chat_guide_price(plan, index)?,
        };
        let prices = OptionPrices {
            edit: self.money(edit.total()),
            clip: clip.map(|estimate| self.money(estimate.total())),
            edit_then_clip: both.map(|estimate| self.money(estimate.total())),
            edit_clip: edit_clip.map(|estimate| self.money(estimate.total())),
            guide: guide
                .map(|price| self.money(price.usual.unwrap_or_else(|| price.estimate.total()))),
        };
        let clip_text = match target {
            ChatTarget::Image => None,
            ChatTarget::Clip => {
                let scene = plan.scene(index).map_err(SceneError::from)?;
                let view = self.clips_view(project, Some(plan))?;
                let model = view.scenes[index]
                    .model
                    .as_ref()
                    .map_or_else(|| "none offered".to_owned(), |model| model.name.to_string());
                Some(match scene.clip() {
                    Some(made) => format!(
                        "{} s long; its next clip is made with {model}. The attached pictures \
                         after the first are its first, middle and last frames, when they could \
                         be taken.",
                        made.seconds
                    ),
                    None => format!("none made yet; it will be made with {model}."),
                })
            }
        };
        let style = &self.video_look(project)?;
        let reference = is_reference_shot(plan, index, style);
        let scene_shows_product = plan
            .scene(index)
            .is_ok_and(|scene| scene.shows_product_in_use());
        values.insert(
            TemplateVariable::Scene,
            scene_text(plan, index, clip_text.as_deref())?,
        );
        values.insert(TemplateVariable::SceneRequest, request.trim().to_owned());
        values.insert(TemplateVariable::SceneChatHistory, history_text(&chat));
        values.insert(
            TemplateVariable::ChatOptions,
            options_text(
                target,
                &prices,
                reference,
                scene_shows_product,
                plan.scene(index).is_ok_and(|scene| scene.clip().is_some()),
            ),
        );
        values.insert(
            TemplateVariable::ReplyLanguage,
            language_name(self.ui_language()).to_owned(),
        );
        template
            .body
            .render(&values)
            // Every scene chat variable has a value above.
            .map_err(|missing| SceneChatError::Repository(RepositoryError(Box::new(missing))))
    }

    /// Scene `index`'s chat.
    pub fn scene_chat(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<SceneChatView, SceneChatError> {
        let _writing = self.writing_for(project);
        let video = self.scenes_project(project)?;
        let plan = self.own_plan(project)?;
        let scene = plan.scene(index).map_err(SceneError::from)?;
        let jobs = self.jobs();
        let image = scene.image().map(|image| image.generation.id);
        let clip = scene.clip().map(|clip| clip.generation.id);
        let pending = scene.pending().is_some() || scene.pending_clip().is_some();
        let pending_job = scene.pending().and_then(|image| image.generation.job);
        let pending_clip_job = scene.pending_clip().and_then(|clip| clip.generation.job);
        // The scene's motion guide, by its fingerprint and the job that
        // wrote it (#645).
        let guide = scene.motion_guide();
        let fingerprint = guide.map(bardo_domain::SceneGuide::fingerprint);
        let guide_job = guide.and_then(|guide| guide.job.clone());
        let guide_approved = guide.is_some_and(|guide| guide.approved);
        // Where a job of an applied option stands: `review` when what it
        // made waits for review.
        let state_of =
            |job: JobId, review: bool, working: AppliedState, waiting: AppliedState| match jobs
                .iter()
                .find(|candidate| candidate.id() == job)
            {
                Some(found) if self.at_work(found) => working,
                _ if review => waiting,
                Some(found) if matches!(found.state(), JobState::Failed) => {
                    AppliedState::Failed(found.failure().cloned())
                }
                Some(found) if matches!(found.state(), JobState::Cancelled) => {
                    AppliedState::Failed(None)
                }
                _ => AppliedState::Ended,
            };
        let messages = self.scene_chats.scene_chat(plan.id, index)?;
        let wrote: HashMap<JobId, bardo_domain::TextProvider> = if messages.is_empty() {
            HashMap::new()
        } else {
            self.cost_book
                .costs
                .project_costs(project)?
                .into_iter()
                .filter(|record| record.purpose == CostPurpose::SceneChat)
                .filter_map(|record| {
                    Some((record.job?, crate::text_choice::text_of(record.provider)?))
                })
                .collect()
        };
        let lines = messages
            .into_iter()
            .map(|message| {
                let kind = message.proposal().and_then(|proposal| {
                    let applied = message.applied()?;
                    proposal
                        .options()
                        .get(applied.option)
                        .map(|option| option.kind)
                });
                let applied = message.applied().map(|applied| match applied.outcome {
                    Some(ChatOutcome::Used) => AppliedState::Used,
                    Some(ChatOutcome::Kept) => AppliedState::Kept,
                    Some(ChatOutcome::ImageOnly) => AppliedState::ImageOnly,
                    None => match (applied.then, kind) {
                        (Some(then), _) => state_of(
                            then,
                            pending_clip_job == Some(then),
                            AppliedState::Animating,
                            AppliedState::ClipReview,
                        ),
                        (None, Some(ChatOptionKind::ChangeGuide)) => {
                            let wrote = guide_job.as_deref() == Some(&applied.job.to_string());
                            match state_of(
                                applied.job,
                                wrote,
                                AppliedState::Working,
                                AppliedState::GuideReview,
                            ) {
                                AppliedState::GuideReview if guide_approved => {
                                    AppliedState::GuideApproved
                                }
                                state => state,
                            }
                        }
                        (None, Some(ChatOptionKind::NewClip | ChatOptionKind::EditClip)) => {
                            state_of(
                                applied.job,
                                pending_clip_job == Some(applied.job),
                                AppliedState::Animating,
                                AppliedState::ClipReview,
                            )
                        }
                        (None, _) => state_of(
                            applied.job,
                            pending_job == Some(applied.job),
                            AppliedState::Working,
                            AppliedState::Review,
                        ),
                    },
                });
                // An option whose image or clip is being made or waits for
                // review is not applied twice, and none is applied over a
                // new image or clip waiting for review: it would be thrown
                // away.
                let applies = message.proposal().is_some_and(|proposal| {
                    (0..proposal.options().len()).any(|option| {
                        message
                            .option_with_guide(option, image, clip, fingerprint.as_deref())
                            .is_ok()
                    })
                }) && !pending
                    && !matches!(
                        applied,
                        Some(
                            AppliedState::Working
                                | AppliedState::Review
                                | AppliedState::Animating
                                | AppliedState::ClipReview
                        )
                    );
                let by = message
                    .job
                    .filter(|_| !message.is_request())
                    .and_then(|job| wrote.get(&job).copied());
                ChatLine {
                    by,
                    message,
                    applied,
                    applies,
                }
            })
            .collect();
        let template = self.channel_template(TemplateKind::SceneChat, video.channel)?;
        let (edit_estimate, clip_estimate, edit_then_clip_estimate) =
            self.option_estimates(&video, &plan, index)?;
        let guide = self.chat_guide_price(&plan, index)?;
        Ok(SceneChatView {
            scene: index,
            lines,
            job: self.chat_jobs(project, plan.id, index).into_iter().last(),
            availability: self.chat_availability(&plan, index),
            clip_availability: self.clip_chat_availability(&plan, index),
            send_estimate: self.estimate(&[chat_call()])?,
            edit_estimate,
            clip_estimate,
            edit_then_clip_estimate,
            edit_clip_estimate: match self.clip_chat_availability(&plan, index) {
                ChatAvailability::Open => self.edit_clip_estimate(&video, &plan, index)?,
                _ => None,
            },
            guide_usual: guide.as_ref().and_then(|price| price.usual),
            guide_estimate: guide.map(|price| price.estimate),
            template: template.number,
        })
    }

    /// Sends the user's request about scene `index`'s `target`: Claude
    /// answers in a job, with a question or a proposal. Past Claude's
    /// budget it needs `consent`.
    pub fn send_scene_chat(
        &self,
        project: VideoProjectId,
        index: usize,
        target: ChatTarget,
        text: &str,
        consent: BudgetConsent,
    ) -> Result<JobId, SceneChatError> {
        let _writing = self.writing_for(project);
        let video = self.scenes_project(project)?;
        let plan = self.own_plan(project)?;
        self.chat_open(&plan, index, target)?;
        let mut request =
            SceneChatMessage::request(plan.id, index, target, text, bardo_domain::now())
                .map_err(SceneChatError::Invalid)?;
        let work = Work::SceneChat {
            project: project.to_string(),
            scene: index,
        };
        if self.work_busy(&work) {
            return Err(SceneChatError::Busy);
        }
        if self.work_key_state(Provider::Claude) == KeyState::NotSet {
            return Err(SceneChatError::MissingKey(Provider::Claude));
        }
        let template = self.channel_template(TemplateKind::SceneChat, video.channel)?;
        let rendered = self.render_chat(&video, &plan, index, target, &template, &request.text)?;
        if let Err(estimate) = self.check_video_budget(project, &[chat_call()], consent)? {
            return Err(SceneChatError::OverBudget(estimate));
        }
        let scene = plan.scene(index).map_err(SceneError::from)?;
        // A request about the clip of a scene that has only its motion
        // guide is about the guide (#645).
        let (clip, guide) = match target {
            ChatTarget::Image => (None, None),
            ChatTarget::Clip => {
                let guide = scene
                    .motion_guide()
                    .map(bardo_domain::SceneGuide::fingerprint);
                if scene.clip().is_none() && guide.is_none() {
                    return Err(SceneChatError::NoClip);
                }
                (scene.clip(), guide)
            }
        };
        let payload = ChatPayload {
            project: project.to_string(),
            plan: plan.id.to_string(),
            scene: index,
            request: request.id.to_string(),
            image: scene
                .image()
                .map(|image| image.generation.id.to_string())
                .ok_or(SceneChatError::NoImage)?,
            scene_prompt: scene.prompt().as_str().to_owned(),
            target: target.code().to_owned(),
            clip: clip.map(|clip| clip.generation.id.to_string()),
            motion_prompt: clip.map(|_| scene.motion_prompt().as_str().to_owned()),
            edit_clip: clip.is_some() && self.edit_clip_estimate(&video, &plan, index)?.is_some(),
            guide,
            template: template.id.to_string(),
            template_number: template.number,
            instructions: rendered.instructions,
            prompt: rendered.prompt,
        };
        let job = Job::new(self.profile.id, JobKind::SceneChat, to_json(&payload));
        request.job = Some(job.id());
        self.scene_chats.save_chat_message(&request)?;
        Ok(self.jobs.enqueue(job)?)
    }

    /// Applies option `option` of the reply `message`: starts the job that
    /// makes it, whose result waits for review. Past a provider's budget
    /// it needs `consent`; *Edit the image, then a new clip* asks about
    /// the edit and the clip together, since its clip starts by itself
    /// once the new image is used.
    pub fn apply_scene_chat_option(
        &self,
        project: VideoProjectId,
        message: SceneChatMessageId,
        option: usize,
        consent: BudgetConsent,
    ) -> Result<JobId, SceneChatError> {
        let _writing = self.writing_for(project);
        let video = self.scenes_project(project)?;
        let plan = self.own_plan(project)?;
        let mut reply = self
            .scene_chats
            .chat_message(message)?
            .filter(|reply| reply.plan == plan.id)
            .ok_or(SceneChatError::MessageNotFound)?;
        let index = reply.scene;
        let scene = plan.scene(index).map_err(SceneError::from)?;
        let image = scene.image().map(|image| image.generation.id);
        let clip = scene.clip().map(|clip| clip.generation.id);
        let guide = scene
            .motion_guide()
            .map(bardo_domain::SceneGuide::fingerprint);
        let chosen = reply
            .option_with_guide(option, image, clip, guide.as_deref())?
            .clone();
        self.chat_open(&plan, index, chosen.kind.target())?;
        let from = image.ok_or(SceneChatError::NoImage)?;
        // A guide change draws no picture and makes no clip: what waits
        // for review is not in its way (#645).
        if chosen.kind.changes_guide() {
            let job = self.change_scene_guide(project, index, &chosen.instruction, consent)?;
            reply.apply(option, job);
            self.scene_chats.save_chat_message(&reply)?;
            return Ok(job);
        }
        if scene.pending().is_some() {
            return Err(SceneChatError::Pending);
        }
        if chosen.kind.makes_clip() && scene.pending_clip().is_some() {
            return Err(SceneChatError::PendingClip);
        }
        let edit = || crate::scenes::ImageEdit {
            instruction: chosen.instruction.clone(),
            prompt: chosen.prompt.clone(),
            from: from.to_string(),
        };
        // The clip price agreed to with the two-step option.
        let mut agreed = None;
        let job = match chosen.kind {
            ChatOptionKind::EditImage => self.edit_scene_image(&plan, index, edit(), consent)?,
            ChatOptionKind::EditClip => {
                // Its look is changed in the image chat, where it is
                // checked against the product.
                if scene.shows_product_in_use() {
                    return Err(SceneChatError::ProductScene);
                }
                self.edit_scene_clip(project, index, &chosen.instruction, consent)
                    .map_err(|error| match error {
                        SceneError::ClipNotEditable => SceneChatError::ClipNotEditable,
                        error => error.into(),
                    })?
            }
            ChatOptionKind::NewClip => {
                self.animate_scene_with(project, index, chosen.motion(), consent)?
            }
            ChatOptionKind::EditImageThenClip => {
                // Its new image waits for the product check before it may
                // be animated: the clip would never start.
                if scene.shows_product_in_use() {
                    return Err(SceneChatError::ProductScene);
                }
                // The clip must be one that can be made before the edit is
                // paid for: a model offered, its key saved, nothing at work.
                let clip_call = self
                    .scene_clip_call(&video, &plan, index)?
                    .ok_or(SceneError::ClipModelNotOffered)?;
                self.require_key(clip_call.provider)?;
                if self.clips_being_made(&plan).contains(&index)
                    || self
                        .clips_view(&video, Some(&plan))?
                        .scenes
                        .get(index)
                        .is_some_and(|view| view.is_busy())
                {
                    return Err(SceneError::Busy.into());
                }
                let clip_price = self.estimate(std::slice::from_ref(&clip_call))?;
                agreed = Some((!clip_price.is_partial()).then_some(clip_price.total()));
                let mut calls = self.edit_calls(&video, &plan, index)?;
                calls.push(clip_call);
                calls.extend(self.clip_review_ahead(&video, 1)?);
                let makes = StepMakes {
                    images: vec![index],
                    ..self.scene_clip_made(&video, &plan, index)?
                };
                if let Err(estimate) = self.check_step_budget(project, &calls, &makes, consent)? {
                    return Err(SceneChatError::OverBudget(estimate));
                }
                self.edit_scene_image(&plan, index, edit(), BudgetConsent::Confirmed)?
            }
            ChatOptionKind::ChangeGuide => unreachable!("a guide change returned above"),
        };
        reply.apply(option, job);
        if let Some(price) = agreed {
            reply.agree_clip_price(price);
        }
        self.scene_chats.save_chat_message(&reply)?;
        Ok(job)
    }

    /// Whether the clip of *Edit the image, then a new clip* may start now
    /// without asking again: within budget and the video's cap, and costing
    /// no more than the `agreed` price (`None`: it had no rate then, and
    /// only a budget reached or the cap stop it).
    fn agreed_clip_fits(
        &self,
        plan: &ScenePlan,
        index: usize,
        agreed: Option<Money>,
    ) -> Result<bool, SceneChatError> {
        let _writing = self.writing_for(plan.project);
        let video = self.scenes_project(plan.project)?;
        let Some(call) = self.scene_clip_call(&video, plan, index)? else {
            return Ok(false);
        };
        // The price agreed to is the clip's; the budgets hold the check
        // that follows it, too (#792).
        let mut calls = vec![call.clone()];
        calls.extend(self.clip_review_ahead(&video, 1)?);
        let within = match self.check_video_budget(plan.project, &calls, BudgetConsent::Ask)? {
            Ok(()) => true,
            Err(estimate) => {
                agreed.is_none()
                    && estimate.is_partial()
                    && estimate.cap.is_none()
                    && estimate.level() != bardo_domain::BudgetLevel::Reached
            }
        };
        let price = self.estimate(std::slice::from_ref(&call))?;
        let same_price = match agreed {
            Some(agreed) => !price.is_partial() && price.total() <= agreed,
            None => true,
        };
        Ok(within && same_price)
    }

    /// Notes how the review of scene `index`'s new image or clip, made by
    /// `job`, ended, in the reply that applied it. A used image makes the
    /// option's prompt the scene's, a used clip its motion prompt (unless
    /// the user changed them since the proposal); the used image of *Edit
    /// the image, then a new clip* starts its clip. Nothing happens for
    /// what no reply applied.
    pub(crate) fn settle_scene_chat(
        &self,
        plan: &mut ScenePlan,
        index: usize,
        job: Option<JobId>,
        outcome: ChatOutcome,
    ) -> Result<(), SceneError> {
        let Some(job) = job else {
            return Ok(());
        };
        let chat = self.scene_chats.scene_chat(plan.id, index)?;
        for mut reply in chat {
            let Some(applied) = reply.applied() else {
                continue;
            };
            let Some(settled) = reply.settle(job, outcome) else {
                continue;
            };
            let Some(proposal) = reply.proposal().cloned() else {
                continue;
            };
            let Some(option) = proposal.options().get(applied.option).cloned() else {
                continue;
            };
            // The image of an image edit was used now; the clip of a new
            // clip, or of the two-step option's second step.
            let clip_settled = applied.then == Some(job)
                || matches!(
                    option.kind,
                    ChatOptionKind::NewClip | ChatOptionKind::EditClip
                );
            if outcome == ChatOutcome::Used && !clip_settled && option.kind.edits_image() {
                // A prompt the user changed since the proposal is theirs:
                // it stays.
                let current = plan.scene(index)?.prompt().as_str().to_owned();
                let prompt = Some(&proposal)
                    .filter(|proposal| proposal.from_prompt().is_none_or(|from| from == current))
                    .and_then(|_| bardo_domain::ScenePrompt::new(&option.prompt).ok());
                if let Some(prompt) = prompt
                    && plan
                        .scene_mut(index, bardo_domain::now())?
                        .edit_prompt(prompt)
                {
                    self.scene_plans.save_scene(plan, index)?;
                    self.saw_plan(plan)?;
                }
            }
            // Likewise a motion prompt the user changed since.
            // A scene with neither its own nor a planned motion prompt
            // moves as its image prompt says: that one changing (with the
            // two-step option's image) is not the user's doing.
            let adopt_motion = |plan: &mut ScenePlan| -> Result<(), SceneError> {
                let scene = plan.scene(index)?;
                let follows_image =
                    scene.own_motion_prompt().is_none() && scene.planned_motion().is_none();
                let current = scene.motion_prompt().as_str().to_owned();
                let motion = option
                    .motion()
                    .filter(|_| {
                        follows_image || proposal.from_motion().is_none_or(|from| from == current)
                    })
                    .and_then(|motion| bardo_domain::ScenePrompt::new(motion).ok());
                if let Some(motion) = motion
                    && plan
                        .scene_mut(index, bardo_domain::now())?
                        .set_motion_prompt(Some(motion))
                {
                    self.scene_plans.save_scene(plan, index)?;
                    self.saw_plan(plan)?;
                }
                Ok(())
            };
            if outcome == ChatOutcome::Used && clip_settled {
                adopt_motion(plan)?;
            }
            if settled == Settled::Animate {
                let started = match self.agreed_clip_fits(plan, index, applied.agreed) {
                    // The user agreed to this price with the edit's.
                    Ok(true) => self
                        .animate_scene_with(
                            plan.project,
                            index,
                            option.motion(),
                            BudgetConsent::Confirmed,
                        )
                        .inspect_err(|error| {
                            tracing::warn!("the scene chat's clip did not start: {error}");
                        })
                        .ok(),
                    Ok(false) => None,
                    Err(error) => {
                        tracing::warn!("the scene chat's clip was not priced: {error}");
                        None
                    }
                };
                if started.is_none() {
                    // Animating the scene again makes the clip asked for.
                    adopt_motion(plan)?;
                }
                reply.animating(started);
            }
            self.scene_chats.save_chat_message(&reply)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
