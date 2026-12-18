//! The scene chat (#367, ADR-0049): the user's requests about one scene's
//! image or clip, Claude's replies, and what was applied of them.
//!
//! A request is answered before anything is paid but the answer: Claude
//! replies with a question, or with a proposal of one or more options,
//! each the English instruction it would send. Applying an option starts
//! its paid job, whose result waits for review as every new image does.
//! An option is tied to the image it was proposed for: once the scene's
//! image changed, it no longer applies.
//!
//! The chat belongs to its scene plan: it stays when the plan is fitted to
//! a new narration and goes when the scenes are planned again.

use std::time::SystemTime;

use serde_json::{Value, json};

use crate::{GenerationId, JobId, Money, RepositoryError, ScenePlanId};

uuid_id!(
    /// Identifies one message of a scene chat.
    SceneChatMessageId
);

/// The most characters a request may have.
pub const MAX_CHAT_REQUEST_CHARS: usize = 1_000;

/// How many of a scene's earlier messages go with a request to Claude.
pub const CHAT_HISTORY_MESSAGES: usize = 12;

/// What a request is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChatTarget {
    /// The scene's image.
    Image,
    /// The scene's clip.
    Clip,
}

impl ChatTarget {
    /// Stable name stored in the database.
    pub fn code(self) -> &'static str {
        match self {
            ChatTarget::Image => "image",
            ChatTarget::Clip => "clip",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "image" => Some(ChatTarget::Image),
            "clip" => Some(ChatTarget::Clip),
            _ => None,
        }
    }
}

/// One way to apply a proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChatOptionKind {
    /// A new image drawn from the scene's current one and the instruction.
    EditImage,
    /// A new clip made by a video model from the scene's current clip and
    /// the instruction, keeping its motion; the scene's image stays (#370).
    EditClip,
    /// A new clip from the scene's current image, moved by a rewritten
    /// motion prompt (#369).
    NewClip,
    /// An image edit, reviewed first; once the new image is used, a new
    /// clip from it (#369).
    EditImageThenClip,
    /// The scene's motion guide written again with the change, drawn again
    /// with the same renderer and left waiting for approval (#645).
    ChangeGuide,
}

impl ChatOptionKind {
    /// Every option, in the order the chat lists the ways of a target.
    pub const ALL: [ChatOptionKind; 5] = [
        ChatOptionKind::EditImage,
        ChatOptionKind::EditClip,
        ChatOptionKind::NewClip,
        ChatOptionKind::EditImageThenClip,
        ChatOptionKind::ChangeGuide,
    ];

    /// Stable name stored with the reply.
    pub fn code(self) -> &'static str {
        match self {
            ChatOptionKind::EditImage => "edit_image",
            ChatOptionKind::EditClip => "edit_clip",
            ChatOptionKind::NewClip => "new_clip",
            ChatOptionKind::EditImageThenClip => "edit_image_then_clip",
            ChatOptionKind::ChangeGuide => "change_guide",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }

    /// What the option changes.
    pub fn target(self) -> ChatTarget {
        match self {
            ChatOptionKind::EditImage => ChatTarget::Image,
            ChatOptionKind::EditClip
            | ChatOptionKind::NewClip
            | ChatOptionKind::EditImageThenClip
            | ChatOptionKind::ChangeGuide => ChatTarget::Clip,
        }
    }

    /// Whether it edits the scene's image (first).
    pub fn edits_image(self) -> bool {
        matches!(
            self,
            ChatOptionKind::EditImage | ChatOptionKind::EditImageThenClip
        )
    }

    /// Whether it ends in a new clip.
    pub fn makes_clip(self) -> bool {
        self.target() == ChatTarget::Clip && self != ChatOptionKind::ChangeGuide
    }

    /// Whether it changes the scene's motion guide (#645).
    pub fn changes_guide(self) -> bool {
        self == ChatOptionKind::ChangeGuide
    }
}

/// An option of a proposal: what it does and the English text it sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatOption {
    pub kind: ChatOptionKind,
    /// What to change, for the image model, or for the video model of a
    /// clip edit; empty for an option that edits nothing.
    pub instruction: String,
    /// The scene's image prompt with the change written in, which becomes
    /// the scene's prompt when the new image is used; empty for an option
    /// that draws nothing.
    pub prompt: String,
    /// The scene's motion prompt rewritten for its new clip, which becomes
    /// the scene's motion prompt when the clip is used; empty when the
    /// option keeps the scene's own (or makes no clip).
    pub motion: String,
}

impl ChatOption {
    /// Whether it holds the texts its kind sends: an image edit its
    /// instruction and prompt, a clip edit its instruction, a new clip its
    /// motion prompt.
    pub fn is_complete(&self) -> bool {
        let filled = |text: &str| !text.trim().is_empty();
        match self.kind {
            ChatOptionKind::EditImage | ChatOptionKind::EditImageThenClip => {
                filled(&self.instruction) && filled(&self.prompt)
            }
            ChatOptionKind::EditClip | ChatOptionKind::ChangeGuide => filled(&self.instruction),
            ChatOptionKind::NewClip => filled(&self.motion),
        }
    }

    /// The motion prompt its clip is made with, when it brings its own.
    pub fn motion(&self) -> Option<&str> {
        Some(self.motion.trim()).filter(|motion| !motion.is_empty())
    }
}

/// Claude's options for a request it understood.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    options: Vec<ChatOption>,
    recommended: usize,
    /// The scene's image the options were proposed for.
    image: GenerationId,
    /// The scene's image prompt the options' prompts were rewritten from;
    /// `None` when not known.
    from_prompt: Option<String>,
    /// For a request about the scene's clip (#369): the clip it was
    /// proposed for.
    clip: Option<GenerationId>,
    /// The scene's motion prompt the options' motion prompts were
    /// rewritten from; `None` when not known.
    from_motion: Option<String>,
    /// For a request made while the scene had a motion guide (#645): the
    /// guide's fingerprint. Once the scene has another guide (or none),
    /// *Change the motion guide* no longer applies.
    guide: Option<String>,
}

/// Why a proposal cannot be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ProposalError {
    #[error("a proposal needs at least one option")]
    NoOptions,
    #[error("an option offers the same thing as another")]
    Repeated,
    #[error("an option lacks the text it sends")]
    Empty,
}

impl Proposal {
    /// A proposal of `options` for the scene's image `image`. The
    /// recommended option is the first one when `recommended` names none.
    pub fn new(
        options: Vec<ChatOption>,
        recommended: usize,
        image: GenerationId,
    ) -> Result<Self, ProposalError> {
        if options.is_empty() {
            return Err(ProposalError::NoOptions);
        }
        if options.iter().any(|option| !option.is_complete()) {
            return Err(ProposalError::Empty);
        }
        for (index, option) in options.iter().enumerate() {
            if options[..index]
                .iter()
                .any(|other| other.kind == option.kind)
            {
                return Err(ProposalError::Repeated);
            }
        }
        let recommended = if recommended < options.len() {
            recommended
        } else {
            0
        };
        Ok(Self {
            options,
            recommended,
            image,
            from_prompt: None,
            clip: None,
            from_motion: None,
            guide: None,
        })
    }

    /// The proposal, made about the scene's clip `clip`, whose motion
    /// prompt was `motion` (#369): a motion prompt the user changed since
    /// is not replaced, and once the scene has another clip its options
    /// no longer apply.
    pub fn for_clip(mut self, clip: GenerationId, motion: impl Into<String>) -> Self {
        self.clip = Some(clip);
        self.from_motion = Some(motion.into());
        self
    }

    /// The proposal, made while the scene's motion guide had fingerprint
    /// `guide` (#645).
    pub fn for_guide(mut self, guide: impl Into<String>) -> Self {
        self.guide = Some(guide.into());
        self
    }

    /// The fingerprint of the motion guide it was proposed for.
    pub fn guide(&self) -> Option<&str> {
        self.guide.as_deref()
    }

    /// The clip it was proposed for, for a request about the clip.
    pub fn clip(&self) -> Option<GenerationId> {
        self.clip
    }

    /// The motion prompt its options' motion prompts were rewritten from.
    pub fn from_motion(&self) -> Option<&str> {
        self.from_motion.as_deref()
    }

    /// The proposal, noting the scene prompt its options' prompts were
    /// rewritten from: a prompt the user changed since is not replaced.
    pub fn with_prompt(mut self, prompt: impl Into<String>) -> Self {
        self.from_prompt = Some(prompt.into());
        self
    }

    /// The scene prompt the options' prompts were rewritten from.
    pub fn from_prompt(&self) -> Option<&str> {
        self.from_prompt.as_deref()
    }

    pub fn options(&self) -> &[ChatOption] {
        &self.options
    }

    pub fn recommended(&self) -> usize {
        self.recommended
    }

    pub fn image(&self) -> GenerationId {
        self.image
    }
}

/// What Claude answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatReply {
    /// It asks the user something before proposing anything.
    Question,
    Proposal(Proposal),
}

/// How the review of an applied option ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatOutcome {
    /// The user used the new image or clip.
    Used,
    /// The user kept the current one.
    Kept,
    /// *Edit the image, then a new clip*: the user used the new image, and
    /// its clip could not be started (#369).
    ImageOnly,
}

impl ChatOutcome {
    pub fn code(self) -> &'static str {
        match self {
            ChatOutcome::Used => "used",
            ChatOutcome::Kept => "kept",
            ChatOutcome::ImageOnly => "image_only",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        [ChatOutcome::Used, ChatOutcome::Kept, ChatOutcome::ImageOnly]
            .into_iter()
            .find(|outcome| outcome.code() == code)
    }
}

/// An option the user applied: its job, and how its review ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Applied {
    pub option: usize,
    /// The job that makes it: for *Edit the image, then a new clip*, the
    /// image edit.
    pub job: JobId,
    /// For *Edit the image, then a new clip*, the clip job started once
    /// the new image was used.
    pub then: Option<JobId>,
    /// For *Edit the image, then a new clip*, the clip's price the user
    /// agreed to when applying it; `None` when it had no rate. A clip
    /// that would cost more by the time the image is used is not started.
    pub agreed: Option<Money>,
    pub outcome: Option<ChatOutcome>,
}

/// What the end of a review means for the reply that applied it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Settled {
    /// The option is done with: its outcome is noted.
    Ended,
    /// The image of *Edit the image, then a new clip* was used: its clip
    /// is to be started now ([`SceneChatMessage::animating`]).
    Animate,
}

/// What a message is.
// A reply is far larger than a request; a scene's chat holds a few dozen
// messages at most, so boxing it would buy nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatEntry {
    /// The user's request about the scene's image or clip.
    Request { target: ChatTarget },
    /// Claude's reply, and the option the user applied of it.
    Reply {
        reply: ChatReply,
        applied: Option<Applied>,
    },
}

/// A request the user cannot send.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ChatRequestError {
    #[error("the request is empty")]
    Empty,
    #[error("the request is too long")]
    TooLong,
}

/// An option that cannot be applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ChatApplyError {
    #[error("the message proposes nothing")]
    NotAProposal,
    #[error("the proposal has no such option")]
    NoSuchOption,
    /// The scene's image changed since the option was proposed.
    #[error("the scene changed since the option was proposed")]
    OutOfDate,
    /// The user already used what an option of this reply made.
    #[error("an option of this reply was already used")]
    AlreadyUsed,
}

/// One message of a scene chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneChatMessage {
    pub id: SceneChatMessageId,
    pub plan: ScenePlanId,
    /// The scene's position in its plan.
    pub scene: usize,
    /// The user's words, or Claude's reply in the interface language.
    pub text: String,
    pub entry: ChatEntry,
    /// The scene chat job that answers a request, or that wrote a reply.
    pub job: Option<JobId>,
    pub at: SystemTime,
}

impl SceneChatMessage {
    /// The user's request about scene `scene`'s `target`, trimmed.
    pub fn request(
        plan: ScenePlanId,
        scene: usize,
        target: ChatTarget,
        text: &str,
        at: SystemTime,
    ) -> Result<Self, ChatRequestError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(ChatRequestError::Empty);
        }
        if text.chars().count() > MAX_CHAT_REQUEST_CHARS {
            return Err(ChatRequestError::TooLong);
        }
        Ok(Self {
            id: SceneChatMessageId::new(),
            plan,
            scene,
            text: text.to_owned(),
            entry: ChatEntry::Request { target },
            job: None,
            at,
        })
    }

    /// Claude's reply to a request about scene `scene`, written by `job`.
    pub fn reply(
        plan: ScenePlanId,
        scene: usize,
        text: &str,
        reply: ChatReply,
        job: JobId,
        at: SystemTime,
    ) -> Self {
        Self {
            id: SceneChatMessageId::new(),
            plan,
            scene,
            text: text.trim().to_owned(),
            entry: ChatEntry::Reply {
                reply,
                applied: None,
            },
            job: Some(job),
            at,
        }
    }

    /// Whether the user wrote it.
    pub fn is_request(&self) -> bool {
        matches!(self.entry, ChatEntry::Request { .. })
    }

    /// What a request is about; `None` for a reply.
    pub fn target(&self) -> Option<ChatTarget> {
        match self.entry {
            ChatEntry::Request { target } => Some(target),
            ChatEntry::Reply { .. } => None,
        }
    }

    /// A reply's proposal; `None` for a question or a request.
    pub fn proposal(&self) -> Option<&Proposal> {
        match &self.entry {
            ChatEntry::Reply {
                reply: ChatReply::Proposal(proposal),
                ..
            } => Some(proposal),
            _ => None,
        }
    }

    /// The option the user applied of a reply.
    pub fn applied(&self) -> Option<Applied> {
        match &self.entry {
            ChatEntry::Reply { applied, .. } => *applied,
            ChatEntry::Request { .. } => None,
        }
    }

    /// Option `option` of this reply, if it may be applied to a scene whose
    /// current image is `image` and clip `clip`: an option is proposed for
    /// one image (and a clip option for one clip), and a reply whose result
    /// the user used is done with.
    pub fn option_for(
        &self,
        option: usize,
        image: Option<GenerationId>,
        clip: Option<GenerationId>,
    ) -> Result<&ChatOption, ChatApplyError> {
        let proposal = self.proposal().ok_or(ChatApplyError::NotAProposal)?;
        let chosen = proposal
            .options
            .get(option)
            .ok_or(ChatApplyError::NoSuchOption)?;
        if self.applied().is_some_and(|applied| {
            matches!(
                applied.outcome,
                Some(ChatOutcome::Used | ChatOutcome::ImageOnly)
            )
        }) {
            return Err(ChatApplyError::AlreadyUsed);
        }
        if image != Some(proposal.image) {
            return Err(ChatApplyError::OutOfDate);
        }
        if chosen.kind.makes_clip() && proposal.clip.is_some() && clip != proposal.clip {
            return Err(ChatApplyError::OutOfDate);
        }
        Ok(chosen)
    }

    /// `option_for`, for a scene whose motion guide now has fingerprint
    /// `guide` (#645): *Change the motion guide* applies only to the guide
    /// it was proposed for.
    pub fn option_with_guide(
        &self,
        option: usize,
        image: Option<GenerationId>,
        clip: Option<GenerationId>,
        guide: Option<&str>,
    ) -> Result<&ChatOption, ChatApplyError> {
        let chosen = self.option_for(option, image, clip)?;
        let proposed = self.proposal().and_then(Proposal::guide);
        if chosen.kind.changes_guide() && (proposed.is_none() || proposed != guide) {
            return Err(ChatApplyError::OutOfDate);
        }
        Ok(chosen)
    }

    /// Notes that the user applied `option` of this reply in `job`. A
    /// reply that is not a proposal is left as it is.
    pub fn apply(&mut self, option: usize, job: JobId) {
        if let ChatEntry::Reply {
            reply: ChatReply::Proposal(_),
            applied,
        } = &mut self.entry
        {
            *applied = Some(Applied {
                option,
                job,
                then: None,
                agreed: None,
                outcome: None,
            });
        }
    }

    /// Notes the clip price the user agreed to when applying *Edit the
    /// image, then a new clip* (`None`: it had no rate).
    pub fn agree_clip_price(&mut self, price: Option<Money>) {
        if let ChatEntry::Reply {
            applied: Some(applied),
            ..
        } = &mut self.entry
        {
            applied.agreed = price;
        }
    }

    /// Notes how the review of what `job` made ended. `None` when this is
    /// not the reply applied in `job`, or its review already ended. The
    /// used image of *Edit the image, then a new clip* ends nothing yet:
    /// its clip comes next ([`Settled::Animate`]); a kept one ends the
    /// option.
    pub fn settle(&mut self, job: JobId, outcome: ChatOutcome) -> Option<Settled> {
        let ChatEntry::Reply {
            reply: ChatReply::Proposal(proposal),
            applied: Some(applied),
        } = &mut self.entry
        else {
            return None;
        };
        if applied.outcome.is_some() {
            return None;
        }
        let two_step = proposal
            .options
            .get(applied.option)
            .is_some_and(|option| option.kind == ChatOptionKind::EditImageThenClip);
        if applied.then == Some(job) {
            applied.outcome = Some(outcome);
            return Some(Settled::Ended);
        }
        if applied.job != job || applied.then.is_some() {
            return None;
        }
        if two_step && outcome == ChatOutcome::Used {
            return Some(Settled::Animate);
        }
        applied.outcome = Some(outcome);
        Some(Settled::Ended)
    }

    /// Notes the clip job `job` started from the used image of *Edit the
    /// image, then a new clip*, or with `None` that it could not start.
    pub fn animating(&mut self, job: Option<JobId>) {
        if let ChatEntry::Reply {
            applied: Some(applied),
            ..
        } = &mut self.entry
        {
            match job {
                Some(job) => applied.then = Some(job),
                None => applied.outcome = Some(ChatOutcome::ImageOnly),
            }
        }
    }

    /// A reply as stored: its kind, its options and what was applied.
    pub fn reply_json(&self) -> Option<String> {
        let ChatEntry::Reply { reply, applied } = &self.entry else {
            return None;
        };
        let mut value = match reply {
            ChatReply::Question => json!({ "kind": "question" }),
            ChatReply::Proposal(proposal) => {
                let mut value = json!({
                    "kind": "proposal",
                    "image": proposal.image.to_string(),
                    "from_prompt": proposal.from_prompt,
                    "recommended": proposal.recommended,
                    "options": proposal.options.iter().map(|option| {
                        let mut value = json!({
                            "kind": option.kind.code(),
                            "instruction": option.instruction,
                            "prompt": option.prompt,
                        });
                        if !option.motion.is_empty() {
                            value["motion"] = json!(option.motion);
                        }
                        value
                    }).collect::<Vec<_>>(),
                });
                if let Some(clip) = proposal.clip {
                    value["clip"] = json!(clip.to_string());
                    value["from_motion"] = json!(proposal.from_motion);
                }
                if let Some(guide) = &proposal.guide {
                    value["guide"] = json!(guide);
                }
                value
            }
        };
        if let Some(applied) = applied {
            value["applied"] = json!({
                "option": applied.option,
                "job": applied.job.to_string(),
                "outcome": applied.outcome.map(ChatOutcome::code),
            });
            if let Some(agreed) = applied.agreed {
                value["applied"]["agreed_micros"] = json!(agreed.micros());
            }
            if let Some(then) = applied.then {
                value["applied"]["then"] = json!(then.to_string());
            }
        }
        Some(value.to_string())
    }

    /// A reply read back from [`SceneChatMessage::reply_json`]; `None` for
    /// text that is not one.
    pub fn entry_from_json(text: &str) -> Option<ChatEntry> {
        let value: Value = serde_json::from_str(text).ok()?;
        let reply = match value["kind"].as_str()? {
            "question" => ChatReply::Question,
            "proposal" => {
                let options = value["options"]
                    .as_array()?
                    .iter()
                    .map(|option| {
                        Some(ChatOption {
                            kind: ChatOptionKind::from_code(option["kind"].as_str()?)?,
                            instruction: option["instruction"].as_str()?.to_owned(),
                            prompt: option["prompt"].as_str()?.to_owned(),
                            motion: option["motion"].as_str().unwrap_or_default().to_owned(),
                        })
                    })
                    .collect::<Option<Vec<_>>>()?;
                let image = uuid::Uuid::parse_str(value["image"].as_str()?).ok()?;
                let recommended = usize::try_from(value["recommended"].as_u64()?).ok()?;
                let mut proposal = Proposal::new(options, recommended, image.into()).ok()?;
                if let Some(prompt) = value["from_prompt"].as_str() {
                    proposal = proposal.with_prompt(prompt);
                }
                if let Some(clip) = value["clip"].as_str() {
                    let clip = uuid::Uuid::parse_str(clip).ok()?;
                    proposal = proposal.for_clip(clip.into(), "");
                    proposal.from_motion = value["from_motion"].as_str().map(str::to_owned);
                }
                if let Some(guide) = value["guide"].as_str() {
                    proposal = proposal.for_guide(guide);
                }
                ChatReply::Proposal(proposal)
            }
            _ => return None,
        };
        let applied = match &value["applied"] {
            Value::Null => None,
            applied => Some(Applied {
                option: usize::try_from(applied["option"].as_u64()?).ok()?,
                job: uuid::Uuid::parse_str(applied["job"].as_str()?).ok()?.into(),
                then: match applied["then"].as_str() {
                    Some(then) => Some(uuid::Uuid::parse_str(then).ok()?.into()),
                    None => None,
                },
                agreed: applied["agreed_micros"].as_u64().map(Money::from_micros),
                outcome: match &applied["outcome"] {
                    Value::Null => None,
                    outcome => Some(ChatOutcome::from_code(outcome.as_str()?)?),
                },
            }),
        };
        Some(ChatEntry::Reply { reply, applied })
    }
}

/// Where scene chats are kept.
pub trait SceneChatRepository: Send + Sync {
    /// Scene `scene`'s messages in plan `plan`, oldest first.
    fn scene_chat(
        &self,
        plan: ScenePlanId,
        scene: usize,
    ) -> Result<Vec<SceneChatMessage>, RepositoryError>;

    /// One message, wherever it is.
    fn chat_message(
        &self,
        id: SceneChatMessageId,
    ) -> Result<Option<SceneChatMessage>, RepositoryError>;

    /// Adds `message`, or writes it over the saved one of the same id.
    /// Nothing is saved for a plan that is gone.
    fn save_chat_message(&self, message: &SceneChatMessage) -> Result<(), RepositoryError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(instruction: &str) -> ChatOption {
        ChatOption {
            kind: ChatOptionKind::EditImage,
            instruction: instruction.to_owned(),
            prompt: format!("A kitchen. {instruction}"),
            motion: String::new(),
        }
    }

    fn new_clip(motion: &str) -> ChatOption {
        ChatOption {
            kind: ChatOptionKind::NewClip,
            instruction: String::new(),
            prompt: String::new(),
            motion: motion.to_owned(),
        }
    }

    fn edit_then_clip(instruction: &str) -> ChatOption {
        ChatOption {
            kind: ChatOptionKind::EditImageThenClip,
            ..edit(instruction)
        }
    }

    fn clip_reply(image: GenerationId, clip: GenerationId) -> SceneChatMessage {
        let proposal = Proposal::new(
            vec![
                new_clip("Slow push in."),
                edit_then_clip("Make the cup white."),
            ],
            0,
            image,
        )
        .unwrap()
        .with_prompt("A kitchen.")
        .for_clip(clip, "Fast pan left.");
        SceneChatMessage::reply(
            ScenePlanId::new(),
            2,
            "Vou deixar a câmera mais lenta.",
            ChatReply::Proposal(proposal),
            JobId::new(),
            SystemTime::UNIX_EPOCH,
        )
    }

    fn reply_for(image: GenerationId) -> SceneChatMessage {
        let proposal = Proposal::new(vec![edit("Make the cup white.")], 0, image).unwrap();
        SceneChatMessage::reply(
            ScenePlanId::new(),
            2,
            "Vou deixar a xícara branca.",
            ChatReply::Proposal(proposal),
            JobId::new(),
            SystemTime::UNIX_EPOCH,
        )
    }

    #[test]
    fn a_request_is_trimmed_and_neither_empty_nor_too_long() {
        let request = |text: &str| {
            SceneChatMessage::request(
                ScenePlanId::new(),
                0,
                ChatTarget::Image,
                text,
                SystemTime::UNIX_EPOCH,
            )
        };
        assert_eq!(
            request("  a xícara branca \n").unwrap().text,
            "a xícara branca"
        );
        assert_eq!(request(" \n ").unwrap_err(), ChatRequestError::Empty);
        let long = "é".repeat(MAX_CHAT_REQUEST_CHARS + 1);
        assert_eq!(request(&long).unwrap_err(), ChatRequestError::TooLong);
        assert!(request(&"é".repeat(MAX_CHAT_REQUEST_CHARS)).is_ok());
    }

    #[test]
    fn a_proposal_needs_options_each_with_its_texts_and_none_twice() {
        let image = GenerationId::new();
        assert_eq!(
            Proposal::new(Vec::new(), 0, image).unwrap_err(),
            ProposalError::NoOptions
        );
        assert_eq!(
            Proposal::new(vec![edit(" ")], 0, image).unwrap_err(),
            ProposalError::Empty
        );
        assert_eq!(
            Proposal::new(vec![edit("a"), edit("b")], 0, image).unwrap_err(),
            ProposalError::Repeated
        );
        // A recommendation that names no option falls back to the first.
        assert_eq!(
            Proposal::new(vec![edit("a")], 7, image)
                .unwrap()
                .recommended(),
            0
        );
    }

    #[test]
    fn an_option_applies_only_to_the_image_it_was_proposed_for() {
        let image = GenerationId::new();
        let reply = reply_for(image);
        assert_eq!(
            reply.option_for(0, Some(image), None).unwrap().kind,
            ChatOptionKind::EditImage
        );
        assert_eq!(
            reply
                .option_for(0, Some(GenerationId::new()), None)
                .unwrap_err(),
            ChatApplyError::OutOfDate
        );
        assert_eq!(
            reply.option_for(0, None, None).unwrap_err(),
            ChatApplyError::OutOfDate
        );
        assert_eq!(
            reply.option_for(1, Some(image), None).unwrap_err(),
            ChatApplyError::NoSuchOption
        );
    }

    #[test]
    fn a_question_and_a_request_propose_nothing() {
        let question = SceneChatMessage::reply(
            ScenePlanId::new(),
            0,
            "Qual xícara?",
            ChatReply::Question,
            JobId::new(),
            SystemTime::UNIX_EPOCH,
        );
        assert_eq!(
            question
                .option_for(0, Some(GenerationId::new()), None)
                .unwrap_err(),
            ChatApplyError::NotAProposal
        );
        let request = SceneChatMessage::request(
            ScenePlanId::new(),
            0,
            ChatTarget::Image,
            "branca",
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        assert!(request.is_request());
        assert!(request.reply_json().is_none());
    }

    #[test]
    fn an_applied_option_is_settled_once_by_its_own_job_and_a_used_one_is_done() {
        let image = GenerationId::new();
        let mut reply = reply_for(image);
        let job = JobId::new();
        reply.apply(0, job);
        assert_eq!(reply.settle(JobId::new(), ChatOutcome::Used), None);
        assert_eq!(reply.settle(job, ChatOutcome::Kept), Some(Settled::Ended));
        assert_eq!(reply.settle(job, ChatOutcome::Used), None);
        // Kept: the user may apply it again.
        assert!(reply.option_for(0, Some(image), None).is_ok());
        let again = JobId::new();
        reply.apply(0, again);
        assert_eq!(reply.settle(again, ChatOutcome::Used), Some(Settled::Ended));
        assert_eq!(
            reply.option_for(0, Some(image), None).unwrap_err(),
            ChatApplyError::AlreadyUsed
        );
    }

    #[test]
    fn a_reply_reads_back_as_it_was_stored() {
        let mut reply = reply_for(GenerationId::new());
        let stored = SceneChatMessage::entry_from_json(&reply.reply_json().unwrap()).unwrap();
        assert_eq!(stored, reply.entry);
        let job = JobId::new();
        reply.apply(0, job);
        reply.settle(job, ChatOutcome::Kept);
        let stored = SceneChatMessage::entry_from_json(&reply.reply_json().unwrap()).unwrap();
        assert_eq!(stored, reply.entry);
        let question = SceneChatMessage::reply(
            ScenePlanId::new(),
            0,
            "Qual?",
            ChatReply::Question,
            JobId::new(),
            SystemTime::UNIX_EPOCH,
        );
        let stored = SceneChatMessage::entry_from_json(&question.reply_json().unwrap()).unwrap();
        assert_eq!(stored, question.entry);
        assert!(SceneChatMessage::entry_from_json("{\"kind\":\"other\"}").is_none());
        // A clip proposal, with the second step of its two-step option.
        let mut clip = clip_reply(GenerationId::new(), GenerationId::new());
        let job = JobId::new();
        clip.apply(1, job);
        clip.agree_clip_price(Some(Money::from_cents(60)));
        clip.settle(job, ChatOutcome::Used);
        clip.animating(Some(JobId::new()));
        assert_eq!(clip.applied().unwrap().agreed, Some(Money::from_cents(60)));
        let stored = SceneChatMessage::entry_from_json(&clip.reply_json().unwrap()).unwrap();
        assert_eq!(stored, clip.entry);
    }

    #[test]
    fn each_option_needs_the_text_it_sends() {
        let image = GenerationId::new();
        // A new clip sends a motion prompt and draws nothing.
        assert!(Proposal::new(vec![new_clip("Slow push in.")], 0, image).is_ok());
        assert_eq!(
            Proposal::new(vec![new_clip("  ")], 0, image).unwrap_err(),
            ProposalError::Empty
        );
        // The two-step one edits the image first: it needs its instruction
        // and prompt; its motion prompt may stay the scene's.
        let two_step = edit_then_clip("Make the cup white.");
        assert_eq!(two_step.motion(), None);
        assert!(Proposal::new(vec![two_step], 0, image).is_ok());
        assert_eq!(
            Proposal::new(vec![edit_then_clip(" ")], 0, image).unwrap_err(),
            ProposalError::Empty
        );
        for kind in ChatOptionKind::ALL {
            assert_eq!(ChatOptionKind::from_code(kind.code()), Some(kind));
        }
        // A clip edit sends its instruction to the video model, and
        // neither redraws the image nor rewrites a prompt (#370).
        let edit_clip = |instruction: &str| ChatOption {
            kind: ChatOptionKind::EditClip,
            instruction: instruction.to_owned(),
            prompt: String::new(),
            motion: String::new(),
        };
        assert!(Proposal::new(vec![edit_clip("Make the cup white.")], 0, image).is_ok());
        assert_eq!(
            Proposal::new(vec![edit_clip(" ")], 0, image).unwrap_err(),
            ProposalError::Empty
        );
        assert_eq!(ChatOptionKind::EditClip.target(), ChatTarget::Clip);
        assert!(ChatOptionKind::EditClip.makes_clip());
        assert!(!ChatOptionKind::EditClip.edits_image());
        assert_eq!(ChatOptionKind::EditClip.code(), "edit_clip");
        assert!(ChatOptionKind::EditImageThenClip.edits_image());
        assert!(ChatOptionKind::EditImageThenClip.makes_clip());
        assert!(!ChatOptionKind::NewClip.edits_image());
        assert!(!ChatOptionKind::EditImage.makes_clip());
    }

    #[test]
    fn a_clip_option_applies_only_to_the_image_and_clip_it_was_proposed_for() {
        let (image, clip) = (GenerationId::new(), GenerationId::new());
        let reply = clip_reply(image, clip);
        assert_eq!(reply.proposal().unwrap().clip(), Some(clip));
        assert_eq!(
            reply.proposal().unwrap().from_motion(),
            Some("Fast pan left.")
        );
        assert!(reply.option_for(0, Some(image), Some(clip)).is_ok());
        assert_eq!(
            reply
                .option_for(0, Some(image), Some(GenerationId::new()))
                .unwrap_err(),
            ChatApplyError::OutOfDate
        );
        assert_eq!(
            reply.option_for(1, Some(image), None).unwrap_err(),
            ChatApplyError::OutOfDate
        );
        assert_eq!(
            reply
                .option_for(0, Some(GenerationId::new()), Some(clip))
                .unwrap_err(),
            ChatApplyError::OutOfDate
        );
    }

    #[test]
    fn the_two_step_option_animates_only_a_used_image_and_ends_with_its_clip() {
        let (image, clip) = (GenerationId::new(), GenerationId::new());
        // The new image kept: the option ends there, nothing animated.
        let mut kept = clip_reply(image, clip);
        let job = JobId::new();
        kept.apply(1, job);
        assert_eq!(kept.settle(job, ChatOutcome::Kept), Some(Settled::Ended));
        assert_eq!(kept.applied().unwrap().outcome, Some(ChatOutcome::Kept));

        // Used: its clip comes next, and the clip's review ends it.
        let mut used = clip_reply(image, clip);
        used.apply(1, job);
        assert_eq!(used.settle(job, ChatOutcome::Used), Some(Settled::Animate));
        assert_eq!(used.applied().unwrap().outcome, None);
        let animate = JobId::new();
        used.animating(Some(animate));
        assert_eq!(used.settle(job, ChatOutcome::Used), None, "settled once");
        assert_eq!(
            used.settle(animate, ChatOutcome::Kept),
            Some(Settled::Ended)
        );
        assert_eq!(used.applied().unwrap().outcome, Some(ChatOutcome::Kept));
        assert_eq!(used.settle(animate, ChatOutcome::Used), None);

        // Used, and the clip could not start.
        let mut stuck = clip_reply(image, clip);
        stuck.apply(1, job);
        stuck.settle(job, ChatOutcome::Used);
        stuck.animating(None);
        assert_eq!(
            stuck.applied().unwrap().outcome,
            Some(ChatOutcome::ImageOnly)
        );
        assert_eq!(
            stuck.option_for(1, Some(image), Some(clip)).unwrap_err(),
            ChatApplyError::AlreadyUsed
        );

        // A new clip ends with its own review.
        let mut new = clip_reply(image, clip);
        new.apply(0, job);
        assert_eq!(new.settle(job, ChatOutcome::Used), Some(Settled::Ended));
    }

    #[test]
    fn a_guide_change_applies_to_the_guide_it_was_proposed_for_only() {
        let image = GenerationId::new();
        let change = ChatOption {
            kind: ChatOptionKind::ChangeGuide,
            instruction: "Make the push in slower and hold the last shot longer.".to_owned(),
            prompt: String::new(),
            motion: String::new(),
        };
        assert!(change.is_complete());
        assert!(!ChatOptionKind::ChangeGuide.makes_clip());
        assert_eq!(ChatOptionKind::ChangeGuide.target(), ChatTarget::Clip);
        let proposal = Proposal::new(vec![change], 0, image)
            .unwrap()
            .for_guide("0123456789abcdef");
        let reply = SceneChatMessage::reply(
            ScenePlanId::new(),
            0,
            "Vou deixar o movimento mais lento.",
            ChatReply::Proposal(proposal),
            JobId::new(),
            SystemTime::UNIX_EPOCH,
        );
        // No clip yet: the guide comes before the clip is paid for.
        assert!(
            reply
                .option_with_guide(0, Some(image), None, Some("0123456789abcdef"))
                .is_ok()
        );
        assert_eq!(
            reply
                .option_with_guide(0, Some(image), None, Some("fedcba9876543210"))
                .unwrap_err(),
            ChatApplyError::OutOfDate
        );
        assert_eq!(
            reply
                .option_with_guide(0, Some(image), None, None)
                .unwrap_err(),
            ChatApplyError::OutOfDate
        );
        // It survives being stored.
        let stored = SceneChatMessage::entry_from_json(&reply.reply_json().unwrap()).unwrap();
        let ChatEntry::Reply {
            reply: ChatReply::Proposal(read),
            ..
        } = stored
        else {
            panic!("a proposal");
        };
        assert_eq!(read.guide(), Some("0123456789abcdef"));
        assert_eq!(read.options()[0].kind, ChatOptionKind::ChangeGuide);
    }
}
