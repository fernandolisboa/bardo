//! Making highlights in a batch (#711, `docs/spec/highlights.md`, *Making
//! highlights* and *Options*): the options a highlight's video is made
//! with, how far a making goes, and what comes next for each video.
//!
//! Each step of a making is a job that is there with or without a batch:
//! the cut, the render, the posts. What comes next is worked out from how
//! those jobs stand, never from what the batch remembers having started, so
//! closing Bardo between two steps starts nothing twice (ADR-0030).

use std::fmt;
use std::sync::Arc;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::{
    AspectRatio, CaptionLanguage, ChannelId, ContentLanguage, CreditPlaces, Framing, Gate,
    GateLevel, JobId, MaxDuration, Network, OnScreenCredit, OpeningLine, PartBackdrop, PartChoice,
    PartKind, PersonaId, ProfileId, Provider, RepositoryError, SoundtrackId, SourceVideoId,
    TouchChoice, TranscriptionProvider, TranslationShown, VideoCodec, VideoFormat, VideoProjectId,
    VoiceChoice, VoiceTreatment,
};

/// How a highlight's picture fills a vertical frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum HighlightFrame {
    /// The window goes with whoever speaks.
    #[default]
    Follow,
    /// The whole picture, over a blur of itself.
    Blur,
    /// The window stays in the middle.
    Middle,
}

impl HighlightFrame {
    pub const ALL: [HighlightFrame; 3] = [
        HighlightFrame::Follow,
        HighlightFrame::Blur,
        HighlightFrame::Middle,
    ];

    pub fn code(self) -> &'static str {
        match self {
            HighlightFrame::Follow => "follow",
            HighlightFrame::Blur => "blur",
            HighlightFrame::Middle => "middle",
        }
    }

    pub fn from_code_or_default(code: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|frame| frame.code() == code)
            .unwrap_or_default()
    }

    /// How the clips of a new cut are framed.
    pub fn framing(self) -> Framing {
        match self {
            HighlightFrame::Follow => Framing::Follow,
            HighlightFrame::Blur => Framing::Blur,
            HighlightFrame::Middle => Framing::default(),
        }
    }
}

/// What a highlight's video is made with. All of it is changed later in
/// the Highlight stage or the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HighlightOptions {
    /// Its shape: a short is 9:16, a long one 16:9.
    pub format: VideoFormat,
    pub frame: HighlightFrame,
    pub captions: bool,
    /// The other language the captions are shown in (#718).
    pub language: CaptionLanguage,
    pub places: CreditPlaces,
    /// Its text and rhythm (#713).
    pub touches: TouchChoice,
    /// Its voice and its music (#714).
    pub sound: SoundOptions,
    /// What a narrator says before it and after it (#715).
    pub narration: PartChoice,
}

/// What is done to the sound of a highlight: nothing, until it is asked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SoundOptions {
    pub voice: VoiceChoice,
    pub soundtrack: Option<SoundtrackId>,
}

impl Default for HighlightOptions {
    fn default() -> Self {
        Self {
            format: VideoFormat::Short,
            frame: HighlightFrame::default(),
            captions: true,
            language: CaptionLanguage::default(),
            places: CreditPlaces::default(),
            touches: TouchChoice::default(),
            sound: SoundOptions::default(),
            narration: PartChoice::default(),
        }
    }
}

impl HighlightOptions {
    /// What a channel that remembers no batch starts with: the opening line
    /// for its first seconds and the long pauses shortened, over the plain
    /// options. Pauses stay where a highlight was found in what is `seen`,
    /// since there they hold the moment. Stored options never fall back to
    /// these: what they do not say was off when they were kept.
    pub fn first(seen: bool) -> Self {
        Self {
            touches: TouchChoice {
                opening: OpeningLine::Start,
                pauses: !seen,
                ..TouchChoice::default()
            },
            ..Self::default()
        }
    }

    /// Whether who speaks is looked for: only a 9:16 window follows.
    pub fn follows(&self) -> bool {
        self.frame == HighlightFrame::Follow && self.format.aspect() == AspectRatio::Vertical
    }
}

/// How far a making goes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum MakingGoal {
    /// Cut, to be looked at in the editor.
    Edit,
    Render,
    /// Rendered, with the posts of its networks written.
    #[default]
    Posts,
}

impl MakingGoal {
    pub const ALL: [MakingGoal; 3] = [MakingGoal::Edit, MakingGoal::Render, MakingGoal::Posts];

    pub fn code(self) -> &'static str {
        match self {
            MakingGoal::Edit => "edit",
            MakingGoal::Render => "render",
            MakingGoal::Posts => "posts",
        }
    }

    pub fn from_code_or_default(code: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|goal| goal.code() == code)
            .unwrap_or_default()
    }

    pub fn renders(self) -> bool {
        self != MakingGoal::Edit
    }

    pub fn writes_posts(self) -> bool {
        self == MakingGoal::Posts
    }
}

/// What a batch is asked for, as a channel remembers it and as it is saved
/// under a name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BatchOptions {
    pub options: HighlightOptions,
    pub goal: MakingGoal,
}

impl BatchOptions {
    /// What a channel's first batch starts with; `seen` when it has a
    /// highlight found in the picture.
    pub fn first(seen: bool) -> Self {
        Self {
            options: HighlightOptions::first(seen),
            goal: MakingGoal::default(),
        }
    }
}

/// The options as stored and as a settings file carries them. What is
/// missing, or a newer Bardo wrote, reads as the plain default, so a later
/// option needs no migration.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct StoredOptions {
    goal: Option<String>,
    format: Option<String>,
    frame: Option<String>,
    captions: Option<bool>,
    captions_in: Option<String>,
    captions_show: Option<String>,
    credit_in_text: Option<bool>,
    credit_on_screen: Option<String>,
    credit_card: Option<bool>,
    opening: Option<String>,
    progress_bar: Option<bool>,
    mark: Option<bool>,
    end_card: Option<bool>,
    masks: Option<bool>,
    pauses: Option<bool>,
    fillers: Option<bool>,
    strongest: Option<bool>,
    two_windows: Option<bool>,
    closer: Option<bool>,
    /// What is done to the voice, for everyone: who of a source it is done
    /// to is chosen with the source, and never kept.
    voice: Option<String>,
    narrator: Option<String>,
    dubbed_into: Option<String>,
    soundtrack: Option<String>,
    said_before: Option<String>,
    said_after: Option<String>,
    said_over: Option<String>,
    said_by: Option<String>,
    said_straight_on: Option<bool>,
}

fn identified<T: From<uuid::Uuid>>(id: &Option<String>) -> Option<T> {
    uuid::Uuid::parse_str(id.as_deref()?).ok().map(T::from)
}

fn language(code: &Option<String>) -> ContentLanguage {
    (code.as_deref().and_then(|code| code.parse().ok())).unwrap_or_default()
}

impl StoredOptions {
    fn of(BatchOptions { options, goal }: &BatchOptions) -> Self {
        let touches = &options.touches;
        Self {
            goal: Some(goal.code().to_owned()),
            format: Some(options.format.code().to_owned()),
            frame: Some(options.frame.code().to_owned()),
            captions: Some(options.captions),
            captions_in: Some(options.language.language.code().to_owned()),
            captions_show: Some(options.language.shown.code().to_owned()),
            credit_in_text: Some(options.places.in_text),
            credit_on_screen: Some(options.places.on_screen.code().to_owned()),
            credit_card: Some(options.places.card),
            opening: Some(touches.opening.code().to_owned()),
            progress_bar: Some(touches.progress_bar),
            mark: Some(touches.mark),
            end_card: Some(touches.end_card),
            masks: Some(touches.masks),
            pauses: Some(touches.pauses),
            fillers: Some(touches.fillers),
            strongest: Some(touches.strongest),
            two_windows: Some(touches.two_windows),
            closer: Some(touches.closer),
            voice: Some(options.sound.voice.treatment.code().to_owned()),
            narrator: options.sound.voice.narrator.map(|id| id.to_string()),
            dubbed_into: Some(options.sound.voice.language.code().to_owned()),
            soundtrack: options.sound.soundtrack.map(|id| id.to_string()),
            said_before: options.narration.opening.map(|kind| kind.code().to_owned()),
            said_after: options.narration.closing.map(|kind| kind.code().to_owned()),
            said_over: Some(options.narration.backdrop.code().to_owned()),
            said_by: options.narration.narrator.map(|id| id.to_string()),
            said_straight_on: Some(options.narration.straight_on),
        }
    }

    fn options(&self) -> HighlightOptions {
        let first = HighlightOptions::default();
        HighlightOptions {
            format: self
                .format
                .as_deref()
                .and_then(|code| code.parse().ok())
                .unwrap_or(first.format),
            frame: self
                .frame
                .as_deref()
                .map(HighlightFrame::from_code_or_default)
                .unwrap_or_default(),
            captions: self.captions.unwrap_or(first.captions),
            language: CaptionLanguage {
                shown: self
                    .captions_show
                    .as_deref()
                    .map(TranslationShown::from_code_or_default)
                    .unwrap_or_default(),
                language: language(&self.captions_in),
            },
            places: CreditPlaces {
                in_text: self.credit_in_text.unwrap_or(first.places.in_text),
                on_screen: self
                    .credit_on_screen
                    .as_deref()
                    .map(OnScreenCredit::from_code_or_default)
                    .unwrap_or_default(),
                card: self.credit_card.unwrap_or(first.places.card),
            },
            touches: TouchChoice {
                opening: self
                    .opening
                    .as_deref()
                    .map(OpeningLine::from_code_or_default)
                    .unwrap_or_default(),
                progress_bar: self.progress_bar.unwrap_or_default(),
                mark: self.mark.unwrap_or_default(),
                end_card: self.end_card.unwrap_or_default(),
                masks: self.masks.unwrap_or_default(),
                pauses: self.pauses.unwrap_or_default(),
                fillers: self.fillers.unwrap_or_default(),
                strongest: self.strongest.unwrap_or_default(),
                two_windows: self.two_windows.unwrap_or_default(),
                closer: self.closer.unwrap_or_default(),
            },
            sound: SoundOptions {
                voice: VoiceChoice {
                    treatment: self
                        .voice
                        .as_deref()
                        .map(VoiceTreatment::from_code_or_default)
                        .unwrap_or_default(),
                    narrator: identified::<PersonaId>(&self.narrator),
                    speaker: None,
                    language: language(&self.dubbed_into),
                },
                soundtrack: identified(&self.soundtrack),
            },
            narration: PartChoice {
                opening: self.said_before.as_deref().and_then(PartKind::from_code),
                closing: self.said_after.as_deref().and_then(PartKind::from_code),
                backdrop: self
                    .said_over
                    .as_deref()
                    .map(PartBackdrop::from_code_or_default)
                    .unwrap_or_default(),
                narrator: identified(&self.said_by),
                straight_on: self.said_straight_on.unwrap_or_default(),
            },
        }
    }
}

impl BatchOptions {
    pub fn to_json(&self) -> String {
        serde_json::to_string(&StoredOptions::of(self)).expect("options become JSON")
    }

    pub fn from_json(json: &str) -> Self {
        let stored: StoredOptions = serde_json::from_str(json).unwrap_or_default();
        Self {
            options: stored.options(),
            goal: stored
                .goal
                .as_deref()
                .map(MakingGoal::from_code_or_default)
                .unwrap_or_default(),
        }
    }
}

uuid_id!(
    /// Identifies options saved under a name.
    OptionSetId
);

/// The longest name of saved options, in characters.
pub const OPTION_SET_NAME_LIMIT: usize = 60;

/// Options saved under a name, for any source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionSet {
    pub id: OptionSetId,
    pub owner: ProfileId,
    pub name: String,
    pub batch: BatchOptions,
}

/// `name` as options are saved under it: one line, its ends trimmed;
/// `None` when nothing is left or it is too long.
pub fn option_set_name(name: &str) -> Option<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let fits = !name.is_empty()
        && name.chars().count() <= OPTION_SET_NAME_LIMIT
        && !name.chars().any(char::is_control);
    fits.then_some(name)
}

/// One step of a making.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MakingStep {
    Cut,
    /// Its voice is cleaned or changed (#714).
    Voice,
    /// What a narrator says around it is written and read (#715).
    Narration,
    /// Its captions are translated (#718): after the voice, because a dub
    /// brings its own, and after the narrator, whose words are captions too.
    Captions,
    Render,
    Posts,
}

impl MakingStep {
    pub const ALL: [MakingStep; 6] = [
        MakingStep::Cut,
        MakingStep::Voice,
        MakingStep::Narration,
        MakingStep::Captions,
        MakingStep::Render,
        MakingStep::Posts,
    ];

    pub fn code(self) -> &'static str {
        match self {
            MakingStep::Cut => "cut",
            MakingStep::Voice => "voice",
            MakingStep::Captions => "captions",
            MakingStep::Narration => "narration",
            MakingStep::Render => "render",
            MakingStep::Posts => "posts",
        }
    }
}

/// How a step stands, as its jobs and what they left say.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StepStanding {
    #[default]
    NotStarted,
    Working,
    Done,
    Failed,
    /// Stopped by the user.
    Stopped,
    /// It waits for the user to read what was written.
    ToRead,
}

/// How each step of a video's making stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StepStandings {
    pub cut: StepStanding,
    /// Done where nothing is asked of the voice.
    pub voice: StepStanding,
    /// Done where they are shown in no other language.
    pub captions: StepStanding,
    /// Done where the narrator says nothing.
    pub narration: StepStanding,
    pub render: StepStanding,
    pub posts: StepStanding,
}

impl StepStandings {
    pub fn of(&self, step: MakingStep) -> StepStanding {
        match step {
            MakingStep::Cut => self.cut,
            MakingStep::Voice => self.voice,
            MakingStep::Captions => self.captions,
            MakingStep::Narration => self.narration,
            MakingStep::Render => self.render,
            MakingStep::Posts => self.posts,
        }
    }
}

/// What comes next for a video of a batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NextMove {
    /// A step is at work: nothing to do until it ends.
    Wait(MakingStep),
    Start(MakingStep),
    Failed(MakingStep),
    Stopped(MakingStep),
    /// The user is to read what the step wrote before it goes on.
    ToRead(MakingStep),
    /// It is as far as it was asked to go.
    Reached,
}

/// What comes next for a video asked to go as far as `goal`.
pub fn next_move(goal: MakingGoal, standings: &StepStandings) -> NextMove {
    let steps = [
        (MakingStep::Cut, standings.cut, true),
        (MakingStep::Voice, standings.voice, true),
        (MakingStep::Narration, standings.narration, true),
        (MakingStep::Captions, standings.captions, true),
        (MakingStep::Render, standings.render, goal.renders()),
        (MakingStep::Posts, standings.posts, goal.writes_posts()),
    ];
    for (step, standing, asked) in steps {
        if !asked {
            break;
        }
        return match standing {
            StepStanding::Done => continue,
            StepStanding::NotStarted => NextMove::Start(step),
            StepStanding::Working => NextMove::Wait(step),
            StepStanding::Failed => NextMove::Failed(step),
            StepStanding::Stopped => NextMove::Stopped(step),
            StepStanding::ToRead => NextMove::ToRead(step),
        };
    }
    NextMove::Reached
}

/// A quality gate that blocks a network's file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockedNetwork {
    pub network: Network,
    pub gate: Gate,
}

impl BlockedNetwork {
    /// The first of `gates` that blocks `network`'s file.
    pub fn of(network: Network, gates: &[Gate]) -> Option<Self> {
        gates
            .iter()
            .find(|gate| gate.level() == GateLevel::Blocking)
            .map(|gate| Self {
                network,
                gate: *gate,
            })
    }
}

/// A gate that blocks, as stored.
#[derive(Serialize, Deserialize)]
struct StoredBlocked {
    network: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    longest_seconds: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    no_encoder: Option<String>,
}

/// `left_out` as stored.
pub fn left_out_json(left_out: &[BlockedNetwork]) -> String {
    let stored: Vec<StoredBlocked> = left_out
        .iter()
        .map(|left| StoredBlocked {
            network: left.network.code().to_owned(),
            longest_seconds: match left.gate {
                Gate::TooLong { limit } => Some(limit.seconds()),
                _ => None,
            },
            no_encoder: match left.gate {
                Gate::NoEncoder(codec) => Some(codec.code().to_owned()),
                _ => None,
            },
        })
        .collect();
    serde_json::to_string(&stored).expect("networks become JSON")
}

/// What [`left_out_json`] stored; what does not read is left aside.
pub fn left_out_from_json(json: &str) -> Vec<BlockedNetwork> {
    let stored: Vec<StoredBlocked> = serde_json::from_str(json).unwrap_or_default();
    stored
        .into_iter()
        .filter_map(|stored| {
            let gate = match (stored.longest_seconds, stored.no_encoder) {
                (Some(seconds), _) => Gate::TooLong {
                    limit: MaxDuration::from_seconds(seconds).ok()?,
                },
                (None, Some(codec)) => Gate::NoEncoder(codec.parse::<VideoCodec>().ok()?),
                (None, None) => return None,
            };
            Some(BlockedNetwork {
                network: stored.network.parse().ok()?,
                gate,
            })
        })
        .collect()
}

/// Why a video of a batch stopped before its goal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "why", rename_all = "snake_case")]
pub enum MakingHalt {
    /// The step's own job failed, and says why.
    Failed { step: MakingStep },
    /// The user stopped it.
    Stopped { step: MakingStep },
    /// What a narrator is to say is written, and waits for the user.
    TextToRead,
    /// Every file is blocked by a quality gate: what is left out says
    /// which.
    Gates,
    /// The step would go past a budget, or the video's own spend cap.
    OverBudget { step: MakingStep },
    /// There is no room for what the step makes, in bytes.
    DiskFull { step: MakingStep, needed: u64 },
    /// The key of the provider the step needs is not saved.
    MissingKey { step: MakingStep, provider: KeyOf },
    /// The source, or its file, is not where it was.
    SourceAway,
    /// The step could not start, for what its own stage says.
    NotStarted { step: MakingStep },
}

impl MakingHalt {
    /// The step it stands before.
    pub fn step(&self) -> MakingStep {
        match self {
            MakingHalt::Failed { step }
            | MakingHalt::Stopped { step }
            | MakingHalt::OverBudget { step }
            | MakingHalt::DiskFull { step, .. }
            | MakingHalt::MissingKey { step, .. }
            | MakingHalt::NotStarted { step } => *step,
            MakingHalt::SourceAway => MakingStep::Cut,
            MakingHalt::Gates => MakingStep::Render,
            MakingHalt::TextToRead => MakingStep::Narration,
        }
    }
}

/// A provider, stored by its code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyOf(pub Provider);

impl Serialize for KeyOf {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.0.code())
    }
}

impl<'de> Deserialize<'de> for KeyOf {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let code = String::deserialize(deserializer)?;
        code.parse()
            .map(KeyOf)
            .map_err(|_| serde::de::Error::custom("an unknown provider"))
    }
}

/// How far the making of a video of a batch is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MakingProgress {
    /// Bardo takes it on, step by step.
    #[default]
    Going,
    Halted(MakingHalt),
    Reached,
}

impl MakingProgress {
    /// The code and the reason it is stored under.
    pub fn stored(&self) -> (&'static str, Option<String>) {
        match self {
            MakingProgress::Going => ("going", None),
            MakingProgress::Halted(halt) => (
                "halted",
                Some(serde_json::to_string(halt).expect("a reason becomes JSON")),
            ),
            MakingProgress::Reached => ("reached", None),
        }
    }

    pub fn restore(state: &str, halt: Option<&str>) -> Self {
        match state {
            "going" => MakingProgress::Going,
            "reached" => MakingProgress::Reached,
            _ => MakingProgress::Halted(
                halt.and_then(|halt| serde_json::from_str(halt).ok())
                    .unwrap_or(MakingHalt::NotStarted {
                        step: MakingStep::Cut,
                    }),
            ),
        }
    }
}

impl fmt::Display for MakingProgress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.stored().0)
    }
}

/// What a batch remembers of one of its videos.
#[derive(Debug, Clone, PartialEq)]
pub struct HighlightMaking {
    pub project: VideoProjectId,
    pub owner: ProfileId,
    pub goal: MakingGoal,
    /// Who hears first what nobody read of it, as the user agreed: `None`
    /// when it goes on without.
    pub hear: Option<TranscriptionProvider>,
    /// The user saw the estimate go past a budget and went on.
    pub over_budget: bool,
    pub progress: MakingProgress,
    /// The networks a quality gate left without a file.
    pub left_out: Vec<BlockedNetwork>,
    /// The job that failed or was stopped before the user asked to try
    /// again: it no longer counts.
    pub past: Option<JobId>,
    /// Nobody watched it to the end yet.
    pub to_watch: bool,
    pub asked_at: SystemTime,
}

/// Persistence port for batches and their options.
pub trait HighlightMakingRepository: Send + Sync {
    fn highlight_making(
        &self,
        project: VideoProjectId,
    ) -> Result<Option<HighlightMaking>, RepositoryError>;

    /// The videos of `owner` a batch still takes on, the first asked for
    /// first.
    fn makings_going(&self, owner: ProfileId) -> Result<Vec<HighlightMaking>, RepositoryError>;

    /// The videos of batches made from the highlights of `source`.
    fn makings_of(&self, source: SourceVideoId) -> Result<Vec<HighlightMaking>, RepositoryError>;

    /// Saves everything but whether it is still to watch, which only
    /// [`HighlightMakingRepository::set_to_watch`] changes once it is
    /// there. A video deleted meanwhile is left alone.
    fn save_making(&self, making: &HighlightMaking) -> Result<(), RepositoryError>;

    fn set_to_watch(&self, project: VideoProjectId, to_watch: bool) -> Result<(), RepositoryError>;

    /// The options the last batch of the channel used, or the last under
    /// *No project*.
    fn last_options(
        &self,
        owner: ProfileId,
        channel: Option<ChannelId>,
    ) -> Result<Option<BatchOptions>, RepositoryError>;

    fn save_last_options(
        &self,
        owner: ProfileId,
        channel: Option<ChannelId>,
        batch: &BatchOptions,
    ) -> Result<(), RepositoryError>;

    /// The options saved under a name, by name.
    fn option_sets(&self, owner: ProfileId) -> Result<Vec<OptionSet>, RepositoryError>;

    /// Saves options under `name`, in the place of those already there.
    fn save_option_set(
        &self,
        owner: ProfileId,
        name: &str,
        batch: &BatchOptions,
    ) -> Result<OptionSetId, RepositoryError>;

    fn delete_option_set(&self, owner: ProfileId, id: OptionSetId) -> Result<(), RepositoryError>;
}

impl<T: HighlightMakingRepository + ?Sized> HighlightMakingRepository for Arc<T> {
    fn highlight_making(
        &self,
        project: VideoProjectId,
    ) -> Result<Option<HighlightMaking>, RepositoryError> {
        (**self).highlight_making(project)
    }

    fn makings_going(&self, owner: ProfileId) -> Result<Vec<HighlightMaking>, RepositoryError> {
        (**self).makings_going(owner)
    }

    fn makings_of(&self, source: SourceVideoId) -> Result<Vec<HighlightMaking>, RepositoryError> {
        (**self).makings_of(source)
    }

    fn save_making(&self, making: &HighlightMaking) -> Result<(), RepositoryError> {
        (**self).save_making(making)
    }

    fn set_to_watch(&self, project: VideoProjectId, to_watch: bool) -> Result<(), RepositoryError> {
        (**self).set_to_watch(project, to_watch)
    }

    fn last_options(
        &self,
        owner: ProfileId,
        channel: Option<ChannelId>,
    ) -> Result<Option<BatchOptions>, RepositoryError> {
        (**self).last_options(owner, channel)
    }

    fn save_last_options(
        &self,
        owner: ProfileId,
        channel: Option<ChannelId>,
        batch: &BatchOptions,
    ) -> Result<(), RepositoryError> {
        (**self).save_last_options(owner, channel, batch)
    }

    fn option_sets(&self, owner: ProfileId) -> Result<Vec<OptionSet>, RepositoryError> {
        (**self).option_sets(owner)
    }

    fn save_option_set(
        &self,
        owner: ProfileId,
        name: &str,
        batch: &BatchOptions,
    ) -> Result<OptionSetId, RepositoryError> {
        (**self).save_option_set(owner, name, batch)
    }

    fn delete_option_set(&self, owner: ProfileId, id: OptionSetId) -> Result<(), RepositoryError> {
        (**self).delete_option_set(owner, id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn standing(cut: StepStanding, render: StepStanding, posts: StepStanding) -> StepStandings {
        StepStandings {
            cut,
            voice: StepStanding::Done,
            captions: StepStanding::Done,
            narration: StepStanding::Done,
            render,
            posts,
        }
    }

    #[test]
    fn what_a_narrator_says_waits_for_the_user_before_anything_is_rendered() {
        use StepStanding::{Done, Failed, NotStarted, ToRead};
        let next = |goal, voice, narration| {
            next_move(
                goal,
                &StepStandings {
                    cut: Done,
                    voice,
                    captions: Done,
                    narration,
                    ..StepStandings::default()
                },
            )
        };
        let step = MakingStep::Narration;
        for goal in MakingGoal::ALL {
            assert_eq!(
                next(goal, NotStarted, NotStarted),
                NextMove::Start(MakingStep::Voice)
            );
            assert_eq!(next(goal, Done, NotStarted), NextMove::Start(step));
            assert_eq!(next(goal, Done, ToRead), NextMove::ToRead(step));
            assert_eq!(next(goal, Done, Failed), NextMove::Failed(step));
        }
        assert_eq!(
            next(MakingGoal::Render, Done, Done),
            NextMove::Start(MakingStep::Render)
        );
    }

    #[test]
    fn the_voice_is_made_once_the_piece_is_cut_and_before_anything_is_rendered() {
        use StepStanding::{Done, NotStarted, Working};
        let next = |goal, cut, voice| {
            next_move(
                goal,
                &StepStandings {
                    cut,
                    voice,
                    captions: Done,
                    narration: Done,
                    ..StepStandings::default()
                },
            )
        };
        for goal in MakingGoal::ALL {
            assert_eq!(
                next(goal, NotStarted, NotStarted),
                NextMove::Start(MakingStep::Cut)
            );
            assert_eq!(
                next(goal, Done, NotStarted),
                NextMove::Start(MakingStep::Voice)
            );
            assert_eq!(next(goal, Done, Working), NextMove::Wait(MakingStep::Voice));
        }
        assert_eq!(next(MakingGoal::Edit, Done, Done), NextMove::Reached);
    }

    #[test]
    fn captions_are_translated_after_the_voice_and_after_a_narrator_speaks() {
        use StepStanding::{Done, NotStarted};
        let next = |voice, narration, captions| {
            next_move(
                MakingGoal::Edit,
                &StepStandings {
                    cut: Done,
                    voice,
                    narration,
                    captions,
                    ..StepStandings::default()
                },
            )
        };
        assert_eq!(
            next(NotStarted, NotStarted, NotStarted),
            NextMove::Start(MakingStep::Voice)
        );
        assert_eq!(
            next(Done, NotStarted, NotStarted),
            NextMove::Start(MakingStep::Narration)
        );
        assert_eq!(
            next(Done, Done, NotStarted),
            NextMove::Start(MakingStep::Captions)
        );
        assert_eq!(next(Done, Done, Done), NextMove::Reached);
    }

    #[test]
    fn each_step_waits_for_the_one_before_and_the_goal_ends_it() {
        use StepStanding::{Done, Failed, NotStarted, Stopped, Working};
        let next = |goal, cut, render, posts| next_move(goal, &standing(cut, render, posts));
        let posts = MakingGoal::Posts;
        for (cut, render, written, expected) in [
            (
                NotStarted,
                NotStarted,
                NotStarted,
                NextMove::Start(MakingStep::Cut),
            ),
            (
                Working,
                NotStarted,
                NotStarted,
                NextMove::Wait(MakingStep::Cut),
            ),
            (
                Done,
                NotStarted,
                NotStarted,
                NextMove::Start(MakingStep::Render),
            ),
            (
                Done,
                Failed,
                NotStarted,
                NextMove::Failed(MakingStep::Render),
            ),
            (Done, Done, NotStarted, NextMove::Start(MakingStep::Posts)),
            (Done, Done, Working, NextMove::Wait(MakingStep::Posts)),
            (Done, Done, Stopped, NextMove::Stopped(MakingStep::Posts)),
            (Done, Done, Done, NextMove::Reached),
            // Cut again by hand: what came after waits.
            (Working, Done, Done, NextMove::Wait(MakingStep::Cut)),
        ] {
            assert_eq!(next(posts, cut, render, written), expected);
        }
        assert_eq!(
            next(MakingGoal::Edit, Done, NotStarted, NotStarted),
            NextMove::Reached
        );
        assert_eq!(
            next(MakingGoal::Render, Done, Done, NotStarted),
            NextMove::Reached
        );
    }

    #[test]
    fn options_keep_what_was_chosen_and_what_does_not_read_starts_over() {
        let chosen = BatchOptions {
            options: HighlightOptions {
                format: VideoFormat::Long,
                frame: HighlightFrame::Blur,
                captions: false,
                language: CaptionLanguage {
                    shown: TranslationShown::Under,
                    language: ContentLanguage::Spanish,
                },
                places: CreditPlaces {
                    in_text: false,
                    on_screen: OnScreenCredit::Throughout,
                    card: true,
                },
                touches: TouchChoice {
                    opening: OpeningLine::Throughout,
                    progress_bar: true,
                    mark: true,
                    end_card: true,
                    masks: true,
                    pauses: true,
                    fillers: true,
                    strongest: true,
                    two_windows: true,
                    closer: true,
                },
                sound: SoundOptions {
                    voice: VoiceChoice {
                        treatment: VoiceTreatment::Change,
                        narrator: Some(PersonaId::new()),
                        speaker: None,
                        language: ContentLanguage::French,
                    },
                    soundtrack: Some(SoundtrackId::new()),
                },
                narration: PartChoice {
                    opening: Some(PartKind::Question),
                    closing: Some(PartKind::View),
                    backdrop: PartBackdrop::Muted,
                    narrator: Some(PersonaId::new()),
                    straight_on: true,
                },
            },
            goal: MakingGoal::Edit,
        };
        assert_eq!(BatchOptions::from_json(&chosen.to_json()), chosen);
        // Who it is done to is someone of one source.
        let mut one = chosen;
        one.options.sound.voice.speaker = Some(3);
        assert_eq!(BatchOptions::from_json(&one.to_json()), chosen);
        // Options kept before there were any (#713) have none of them on.
        let older = BatchOptions::from_json(r#"{"frame":"blur"}"#).options;
        assert_eq!(older.frame, HighlightFrame::Blur);
        assert_eq!(older.touches, TouchChoice::default());
        for missing in ["", "{}", "[1]", r#"{"frame":"sideways","format":"cube"}"#] {
            assert_eq!(BatchOptions::from_json(missing), BatchOptions::default());
        }
        let first = BatchOptions::first(false);
        assert_eq!(first.goal, MakingGoal::Posts);
        assert!(first.options.captions && first.options.follows());
        assert!(!chosen.options.follows());
    }

    #[test]
    fn a_halt_keeps_its_reason() {
        for halt in [
            MakingHalt::Failed {
                step: MakingStep::Render,
            },
            MakingHalt::Gates,
            MakingHalt::TextToRead,
            MakingHalt::OverBudget {
                step: MakingStep::Posts,
            },
            MakingHalt::DiskFull {
                step: MakingStep::Cut,
                needed: 7,
            },
            MakingHalt::MissingKey {
                step: MakingStep::Posts,
                provider: KeyOf(Provider::Claude),
            },
            MakingHalt::SourceAway,
            MakingHalt::NotStarted {
                step: MakingStep::Render,
            },
        ] {
            let progress = MakingProgress::Halted(halt);
            let (state, reason) = progress.stored();
            assert_eq!(MakingProgress::restore(state, reason.as_deref()), progress);
        }
        for progress in [MakingProgress::Going, MakingProgress::Reached] {
            assert_eq!(MakingProgress::restore(progress.stored().0, None), progress);
        }
        // Written by a newer Bardo: it waits for the user all the same.
        for reason in [None, Some("{}"), Some(r#"{"why":"eclipse"}"#)] {
            assert_eq!(
                MakingProgress::restore("halted", reason),
                MakingProgress::Halted(MakingHalt::NotStarted {
                    step: MakingStep::Cut
                })
            );
        }
    }

    #[test]
    fn a_blocked_network_keeps_the_gate_that_blocks_it() {
        let limit = MaxDuration::from_seconds(180).unwrap();
        let long = BlockedNetwork::of(
            Network::YouTube,
            &[Gate::CaptionsOff, Gate::TooLong { limit }],
        )
        .unwrap();
        assert_eq!(long.gate, Gate::TooLong { limit });
        assert_eq!(BlockedNetwork::of(Network::X, &[Gate::CaptionsOff]), None);
        let left = [
            long,
            BlockedNetwork {
                network: Network::X,
                gate: Gate::NoEncoder(VideoCodec::Hevc),
            },
        ];
        assert_eq!(left_out_from_json(&left_out_json(&left)), left);
        assert!(left_out_from_json("?").is_empty());
    }

    #[test]
    fn options_are_saved_under_one_line_of_text() {
        assert_eq!(
            option_set_name("  Podcast \n two "),
            Some("Podcast two".into())
        );
        assert_eq!(option_set_name(" \t"), None);
        assert_eq!(
            option_set_name(&"a".repeat(OPTION_SET_NAME_LIMIT + 1)),
            None
        );
    }
}
