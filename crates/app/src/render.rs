//! The final render (PRD stories 71-75). From the editor or the project's
//! Render stage the user opens the review: the cut's length, frame shape,
//! loudness and captions, and every network account of the channel as a
//! target in its render preset. Quality gates (`bardo_domain::Gate`) flag
//! what would go wrong; a blocking one keeps that target from rendering.
//!
//! Render is irreversible in time, so nothing starts from the review
//! itself: `Bardo::start_render` takes the review the user saw and the
//! targets they confirmed, refuses a cut that changed since, and queues one
//! job. The job keeps the plans it was given, so what renders is what was
//! reviewed, and renders one file per target with the best encoder this
//! machine has (NVENC first, software when the GPU encoder fails), two-pass
//! loudness to the preset's target. Each finished file is recorded and
//! checkpointed; a cancelled or failed render resumes with the targets left.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bardo_domain::{
    AspectRatio, Bitrate, CutFacts, FPS, Gate, Job, JobFailure, JobFailureKind, JobId, JobKind,
    Loudness, MaxDuration, MeasuredLoudness, Network, NetworkAccountId, PresetOverrides, ProfileId,
    Progress, ProjectFiles, Render, RenderId, RenderPreset, RenderRepository, RenderedCredits,
    RepositoryError, Resolution, ShownExcerpts, TRUE_PEAK_CEILING, Timeline, VideoMetadataDraft,
    VideoProjectId, block_fingerprint, cut_gates, cut_timing, needs_card, output_gates_with_card,
    warnings_from_json, warnings_json,
};
use bardo_media::MediaEngine;
use bardo_media::ffmpeg::{
    ClipSource, Encoders, FrameSize, LoudnessTarget, MediaError, Monitor, Output, RenderPlan,
    VideoEncoder,
};
use serde::{Deserialize, Serialize};

use crate::attribution::{AttributionSource, CardOrder, plan_files};
use crate::editor::{ClipMedia, EditorError, EditorView, PlanMedia, timeline_plan};
use crate::excerpts::files_shown;
use crate::jobs::{JobContext, JobHandler};
use crate::proxies::{ProxyKind, proxy_name};
use crate::scenes::{id, parse, to_json};
use crate::still_depths::{self, DepthMaker, LoadedDepth};
use crate::{Bardo, Text};

/// How far under the true-peak ceiling normalization aims: AAC encoding
/// after it adds a few tenths of a dB of inter-sample peak.
const CODEC_HEADROOM: f64 = 0.5;

/// AAC at 48 kHz stereo, at the rate every network takes.
const AUDIO_BITRATE: u32 = 192_000;

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("video project not found")]
    ProjectNotFound,
    /// No scene plan and narration yet, so no cut to render.
    #[error("the project has no cut to render")]
    NoCut,
    /// The review's encoders and loudness are not checked yet.
    #[error("the review is not checked yet")]
    NotChecked,
    #[error("no target chosen")]
    NothingChosen,
    /// A chosen target has a blocking gate.
    #[error("a chosen target cannot be rendered")]
    Blocked,
    /// The cut changed after the review: review it again.
    #[error("the cut changed since the review")]
    CutChanged,
    /// Scenes of the product in use wait for the user's check (#279).
    #[error("the product in some scenes is not checked")]
    ProductUnchecked,
    /// The end card waits to be composed with its current design (#281).
    #[error("the end card is out of date")]
    EndCardOutOfDate,
    /// Composed scenes wait for their clip (*To compose*, #472).
    #[error("composed scenes wait for their clip")]
    ScenesToCompose,
    /// Custom scenes wait for their page, their words or their clip (#741).
    #[error("custom scenes wait for their page or their clip")]
    CustomScenes,
    /// 3D scenes wait to be set up, looked at or drawn (#735).
    #[error("3D scenes wait for their clip")]
    ThreeDScenes,
    /// A render of this project is running or waiting.
    #[error("the project is already rendering")]
    AlreadyRendering,
    /// An export of this project is running or waiting: it copies the
    /// files a render would rewrite.
    #[error("the project is exporting")]
    Exporting,
    /// An upload of this project is running or waiting: it sends the file
    /// a render would rewrite.
    #[error("the project is uploading")]
    Uploading,
    #[error(transparent)]
    Media(#[from] MediaError),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl RenderError {
    /// What the render stage says.
    pub fn message(&self) -> Text {
        match self {
            RenderError::ProjectNotFound => Text::ProjectNotFound,
            RenderError::NoCut => Text::RenderNoCut,
            RenderError::NotChecked => Text::RenderChecking,
            RenderError::NothingChosen => Text::RenderNothingChosen,
            RenderError::Blocked => Text::RenderBlocked,
            RenderError::CutChanged => Text::RenderCutChanged,
            RenderError::ProductUnchecked => Text::RenderProductUnchecked,
            RenderError::EndCardOutOfDate => Text::RenderEndCardOutOfDate,
            RenderError::ScenesToCompose => Text::RenderScenesToCompose,
            RenderError::CustomScenes => Text::RenderCustomScenes,
            RenderError::ThreeDScenes => Text::RenderThreeDScenes,
            RenderError::AlreadyRendering => Text::RenderAlreadyRunning,
            RenderError::Exporting => Text::RenderWhileExporting,
            RenderError::Uploading => Text::RenderWhileUploading,
            RenderError::Media(MediaError::NotFound { .. }) => Text::EditorFfmpegMissing,
            RenderError::Media(_) => Text::RenderCheckFailed,
            RenderError::Repository(_) => Text::RenderNotLoaded,
        }
    }
}

impl From<EditorError> for RenderError {
    fn from(error: EditorError) -> Self {
        match error {
            EditorError::Repository(error) => RenderError::Repository(error),
            EditorError::Preview(error) => RenderError::Media(error),
            _ => RenderError::ProjectNotFound,
        }
    }
}

/// One network as a render target: the channel's account on it, or a file
/// no account stands behind (#360).
#[derive(Debug, Clone, PartialEq)]
pub struct RenderTarget {
    pub account: NetworkAccountId,
    pub network: Network,
    /// Empty for a file target.
    pub handle: String,
    /// No account stands behind this target: it renders and exports a
    /// file, and is never uploaded (#341, #360).
    pub file_only: bool,
    /// What this render uses: the network's preset with the account's
    /// overrides, then this video's own settings.
    pub preset: RenderPreset,
    /// The preset without this video's own settings.
    pub default_preset: RenderPreset,
    /// This video's own settings for the network (#360).
    pub settings: PresetOverrides,
    /// Whether the target starts ticked: an account whose file is missing
    /// or out of date, a file target whose file is out of date, and, for
    /// a video with no account at all and nothing rendered yet, the first
    /// file target in the cut's own frame shape.
    pub preselected: bool,
    /// The encoder the render would use, once the machine's are known.
    pub encoder: Option<VideoEncoder>,
    /// The attribution card the file would end on (#442): always on Kick
    /// and TikTok when the video has credits or notices, on the others
    /// when the block does not fit their text. Its seconds count in the
    /// network's duration limit.
    pub card: Option<TargetCard>,
    /// Whether its file goes without the channel's mark and end card,
    /// which the cut has (#713).
    pub bare: bool,
    pub gates: Vec<Gate>,
    /// The file last rendered for this account.
    pub last: Option<Render>,
    /// Whether `last` was rendered from the cut as it is now, in the
    /// preset as it is now, and its file is there.
    pub last_current: bool,
    /// The file of `last` was moved or deleted (#962); not while a render
    /// is writing it again.
    pub file_gone: bool,
    /// `last` shows the cut as it is, but a file it shows was changed to the
    /// basis of commentary, or from it, since (#479).
    pub basis_changed: bool,
}

impl RenderTarget {
    /// Whether nothing blocks this target, as far as is known.
    pub fn can_render(&self) -> bool {
        !self.gates.iter().any(Gate::blocks)
    }

    /// Whether its file is rendered from `plan`.
    fn renders(&self, plan: &CutPlan) -> bool {
        plan.aspect == self.preset.aspect.code() && plan.bare == self.bare
    }

    /// Width and height of the output.
    pub fn size(&self) -> (u32, u32) {
        self.preset.dimensions()
    }
}

/// The attribution card a target's file would end on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetCard {
    /// How long it runs.
    pub length: Duration,
    /// How many pages it shows.
    pub pages: usize,
}

/// What the render review shows: the cut, the targets and their gates.
#[derive(Debug, Clone)]
pub struct RenderReview {
    pub project: VideoProjectId,
    /// A loose video (#341): no channel, so no account behind any target.
    pub loose: bool,
    /// The cut's length, frame shape, captions and missing media, and the
    /// mix's loudness once measured.
    pub cut: CutFacts,
    /// The gates about the cut itself.
    pub gates: Vec<Gate>,
    /// Every network account of the channel, in `Network::ALL` order.
    pub targets: Vec<RenderTarget>,
    /// The scenes (from 0) of the product in use whose picture the user
    /// has not checked (#279): no render starts until each is checked or
    /// shows the product's own image.
    pub unchecked_products: Vec<usize>,
    /// The end card waits to be composed with its current design (#281):
    /// no render starts until it is.
    pub end_card_waits: bool,
    /// Composed scenes wait for their clip (#472, *To compose*): no
    /// render starts until each has one made for what it holds.
    pub scenes_to_compose: bool,
    /// The custom scenes that wait for their page, their words or their
    /// clip (#741): no render starts until none does.
    pub custom_holds: crate::CustomHolds,
    /// Which those are (from 0).
    pub custom_scenes: Vec<usize>,
    /// The 3D scenes that wait to be set up, looked at or drawn (#735), and
    /// which those are (from 0): no render starts until none does.
    pub three_d_holds: crate::ThreeDHolds,
    pub three_d_scenes: Vec<usize>,
    /// The scenes that show a *Quick version* (from 0): a warning gate,
    /// never a lock.
    pub quick_versions: Vec<usize>,
    /// How many values of its composed and custom scenes the value check flags
    /// (#473): a warning gate, never a lock.
    pub values_flagged: usize,
    /// The clips of the cut where a character's mouth does not follow the
    /// voice (#826): a warning gate, never a lock.
    pub mouths_apart: usize,
    /// The scenes (from 0) that wait for their clip and cannot get one: a
    /// picture of their character is gone (#826).
    pub scenes_missing_pictures: Vec<usize>,
    /// How many of the composed scenes that wait get their clip from
    /// *Compose now*.
    pub scenes_can_compose: usize,
    /// A job of the video's scenes is at work, or one cancelled has not let
    /// go yet: *Compose now* waits for it.
    pub composing: bool,
    /// How much of the cut shows someone else's material (#444); `None`
    /// when nothing of it does. Its notice never blocks.
    pub reuse: Option<crate::ReuseNotice>,
    /// The excerpts for commentary on the cut (#479); none of their warnings
    /// blocks.
    pub excerpts: Option<crate::ExcerptsNotice>,
    /// Where the picture does not change for longer than the video's limit
    /// (#475): a warning gate, with its list; never a lock.
    pub pacing: Option<crate::PacingNotice>,
    /// Why the cut turns the synthetic-content disclosure on, in a video
    /// whose dossier uses *Real facts* (#444).
    pub synthetic_reasons: Vec<bardo_domain::SyntheticReason>,
    encoders: Option<Encoders>,
    /// How much of the cut is its end card.
    end_card: Duration,
    /// The cut framed for each shape a target needs, from the originals.
    plans: Vec<CutPlan>,
    /// The files the cut shows that its posts credit, in the order they
    /// first appear (#442).
    credited: Vec<String>,
    /// The attribution card of each target that ends on one.
    cards: Vec<(NetworkAccountId, CardOrder)>,
}

/// The cut framed for one frame shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct CutPlan {
    aspect: String,
    /// The plan's fingerprint: what a render records as its cut.
    cut: String,
    /// Where the cut's clips and narration sit (`cut_timing`); `None` in a
    /// job queued before it was recorded.
    #[serde(default)]
    timing: Option<String>,
    /// Without the channel's mark and end card, for a network whose rules
    /// keep them off a file an app posts (#713).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    bare: bool,
    plan: RenderPlan,
}

/// Whether `network`'s file of `timeline` goes without the channel's mark
/// and end card: TikTok lets no app put a name, a logo or an invitation of
/// its own on what it shares.
fn goes_bare(network: Network, timeline: Option<&Timeline>) -> bool {
    network == Network::TikTok
        && timeline.is_some_and(|timeline| {
            timeline.touches().mark.is_some() || timeline.end_card_span().is_some()
        })
}

impl RenderReview {
    /// Whether the machine's encoders and the mix's loudness are known.
    pub fn is_checked(&self) -> bool {
        self.encoders.is_some() && self.cut.mix.is_some()
    }

    /// How many scenes the whole render waits for: products to check, the
    /// end card and scenes to compose, custom scenes to finish.
    pub fn scenes_waited_for(&self) -> usize {
        self.unchecked_products.len()
            + self.composable()
            + self.scenes_missing_pictures.len()
            + self.custom_holds.all()
            + self.three_d_holds.all()
    }

    /// How many of [`Self::scenes_waited_for`] *Compose now* makes: free,
    /// on the computer.
    pub fn composable(&self) -> usize {
        self.scenes_can_compose + usize::from(self.end_card_waits)
    }

    /// The networks ticked: as the user left each box in `choices`, else as
    /// it starts. One that something blocks has no box, so it is not ticked
    /// whatever `choices` says; what holds the whole render leaves the
    /// ticks as they are.
    pub fn ticked(&self, choices: &[(NetworkAccountId, bool)]) -> Vec<NetworkAccountId> {
        self.targets
            .iter()
            .filter(|target| target.can_render())
            .filter(|target| {
                (choices.iter())
                    .find(|(account, _)| *account == target.account)
                    .map_or(target.preselected, |(_, ticked)| *ticked)
            })
            .map(|target| target.account)
            .collect()
    }

    /// Whether posting comes next (#968): a file shows the cut as it is,
    /// nothing is `ticked` to render and no scene is waited for.
    pub fn leads_to_publish(&self, ticked: usize) -> bool {
        ticked == 0
            && self.scenes_waited_for() == 0
            && self.targets.iter().any(|target| target.last_current)
    }

    /// The targets the user may render now: checked, with nothing blocking.
    pub fn renderable(&self) -> Vec<NetworkAccountId> {
        // Nothing while a scene waits (#279, #281, #472, #741).
        if !self.is_checked() || self.scenes_to_compose || self.scenes_waited_for() > 0 {
            return Vec::new();
        }
        self.targets
            .iter()
            .filter(|target| target.can_render())
            .map(|target| target.account)
            .collect()
    }

    /// The cut in its own frame shape: what checking measures.
    fn checked_plan(&self) -> Option<&CutPlan> {
        self.plans
            .iter()
            .find(|plan| plan.aspect == self.cut.aspect.code() && !plan.bare)
            .or(self.plans.first())
    }

    /// The fingerprint a render of `target` would record as its cut.
    pub(crate) fn cut_of(&self, target: &RenderTarget) -> Option<&str> {
        self.plans
            .iter()
            .find(|plan| target.renders(plan))
            .map(|plan| plan.cut.as_str())
    }

    /// The attribution card the file of `account` would end on.
    pub(crate) fn card_of(&self, account: NetworkAccountId) -> Option<&CardOrder> {
        self.cards
            .iter()
            .find(|(of, _)| *of == account)
            .map(|(_, card)| card)
    }

    /// The files `job` has left, by target and cut, while each would come
    /// out of this review as it was ordered; `None` once one would not.
    pub(crate) fn left_of(&self, job: &Job) -> Option<Vec<(NetworkAccountId, String)>> {
        let payload: RenderPayload = serde_json::from_str(job.payload()).ok()?;
        let ordered = payload
            .excerpts
            .as_deref()
            .and_then(ShownExcerpts::from_json);
        let shown = self.excerpts.as_ref().map(|notice| &notice.shown);
        if payload.credited != self.credited || files_shown(ordered.as_ref()) != files_shown(shown)
        {
            return None;
        }
        let done = job
            .checkpoint()
            .and_then(|checkpoint| serde_json::from_str::<RenderCheckpoint>(checkpoint).ok())
            .unwrap_or_default()
            .done;
        let mut left = Vec::new();
        for order in &payload.outputs {
            let target = self
                .targets
                .iter()
                .find(|target| target.account.to_string() == order.account)?;
            let now = OutputOrder {
                warnings: order.warnings.clone(),
                ..OutputOrder::new(target, self.card_of(target.account), &[])
            };
            let cut = self.cut_of(target)?;
            let planned = payload.plans.iter().any(|plan| {
                plan.aspect == order.aspect && plan.bare == order.bare && plan.cut == cut
            });
            if now != *order || !planned {
                return None;
            }
            if !done.contains(&order.account) {
                left.push((target.account, cut.to_owned()));
            }
        }
        Some(left)
    }

    /// What checking needs, to run off the UI thread.
    pub fn checks(&self) -> RenderChecks {
        RenderChecks {
            media: None,
            plan: self.checked_plan().cloned(),
        }
    }

    /// The review with what checking found: encoders and the mix's
    /// loudness, and the gates that follow from them. Findings about
    /// another cut (it changed since) leave the review unchecked.
    pub fn checked(mut self, found: &CheckFound) -> Self {
        if self.checked_plan().map(|plan| plan.cut.as_str()) != Some(found.cut.as_str()) {
            return self;
        }
        self.cut.mix = Some(found.mix);
        self.encoders = Some(found.encoders.clone());
        self.regate();
        self
    }

    fn regate(&mut self) {
        self.gates = cut_gates(&self.cut);
        if self.values_flagged > 0 {
            self.gates.push(Gate::ValuesFlagged(self.values_flagged));
        }
        if !self.quick_versions.is_empty() {
            self.gates
                .push(Gate::QuickVersions(self.quick_versions.len()));
        }
        if self.mouths_apart > 0 {
            self.gates.push(Gate::MouthsApart(self.mouths_apart));
        }
        self.gates
            .extend(self.pacing.as_ref().map(|pacing| pacing.gate()));
        for target in &mut self.targets {
            target.encoder = self
                .encoders
                .as_ref()
                .and_then(|encoders| encoders.best(target.preset.codec).ok());
            let works = self.encoders.as_ref().map(|_| target.encoder.is_some());
            let card = target.card.map_or(Duration::ZERO, |card| card.length);
            let mut cut = self.cut;
            if target.bare {
                cut.duration = cut.duration.saturating_sub(self.end_card);
            }
            target.gates =
                output_gates_with_card(&cut, target.network, &target.preset, works, card);
        }
    }
}

/// Measures what the review cannot know without ffmpeg: which encoders
/// work and how loud the mix is. Holds no UI state, so it runs on a
/// background thread.
#[derive(Clone)]
pub struct RenderChecks {
    media: Option<Arc<dyn MediaEngine>>,
    plan: Option<CutPlan>,
}

/// What `RenderChecks::run` found, and about which cut.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckFound {
    cut: String,
    encoders: Encoders,
    mix: MeasuredLoudness,
}

impl RenderChecks {
    /// Tries the encoders (once per app run) and measures the mix. Blocks
    /// for a few seconds: call it off the UI thread.
    pub fn run(&self) -> Result<CheckFound, RenderError> {
        let (Some(media), Some(plan)) = (&self.media, &self.plan) else {
            return Err(RenderError::NoCut);
        };
        let encoders = media.encoders()?;
        let mix = media.measure_mix(&plan.plan, &())?;
        Ok(CheckFound {
            cut: plan.cut.clone(),
            encoders,
            mix: measured(mix),
        })
    }
}

fn measured(loudness: bardo_media::ffmpeg::Loudness) -> MeasuredLoudness {
    MeasuredLoudness {
        integrated: f64::from(loudness.integrated),
        true_peak: f64::from(loudness.true_peak),
    }
}

/// Which targets start ticked (`RenderTarget::preselected`): accounts are
/// what the video is for, so they lead; a video with no account at all
/// gets one file in its own frame shape, ready to share.
fn preselect(targets: &mut [RenderTarget], cut: AspectRatio) {
    let any_account = targets.iter().any(|target| !target.file_only);
    let nothing_rendered = targets.iter().all(|target| target.last.is_none());
    let first_file = (!any_account && nothing_rendered)
        .then(|| {
            targets
                .iter()
                .position(|target| target.preset.aspect == cut)
                .or((!targets.is_empty()).then_some(0))
        })
        .flatten();
    for (index, target) in targets.iter_mut().enumerate() {
        target.preselected = if target.file_only {
            (target.last.is_some() && !target.last_current) || first_file == Some(index)
        } else {
            !target.last_current
        };
    }
}

/// A stable fingerprint of a plan (FNV-1a over its JSON): equal plans,
/// equal fingerprints, on any machine and Rust version. Its media go by
/// their names in the project folder, so a data folder that moves (a
/// backup restored, another Windows account) keeps its renders current.
pub(crate) fn fingerprint(plan: &RenderPlan) -> String {
    let name = |path: &mut PathBuf| {
        if let Some(name) = path.file_name() {
            *path = PathBuf::from(name);
        }
    };
    let mut plan = plan.clone();
    for clip in &mut plan.video {
        if let ClipSource::Video(path)
        | ClipSource::Piece(path)
        | ClipSource::Held { path, .. }
        | ClipSource::Still(path) = &mut clip.source
        {
            name(path);
        }
        if let Some(depth) = &mut clip.depth {
            name(depth);
        }
    }
    for clip in plan.audio.iter_mut().flat_map(|track| &mut track.clips) {
        name(&mut clip.source);
    }
    if let Some(mark) = &mut plan.extras.mark {
        name(&mut mark.source);
    }
    let bytes = serde_json::to_vec(&plan).expect("a render plan serializes");
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

/// The file a target renders to, in the project folder: one per network,
/// so a new render replaces the last.
pub(crate) fn render_file(network: Network) -> String {
    format!("render-{}.mp4", network.code())
}

/// Where a project's renders stand, for its Render stage.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RenderSummary {
    /// Whether there is a cut to render.
    pub has_cut: bool,
    /// Files rendered from the cut as it is now.
    pub current: usize,
    /// Files rendered from an earlier cut or preset.
    pub outdated: usize,
    /// Files moved or deleted since they were rendered (#962), whatever
    /// they were rendered from.
    pub gone: usize,
    /// The project's latest render job.
    pub job: Option<Job>,
}

/// One output of a render job: a target, its preset and file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct OutputOrder {
    account: String,
    network: String,
    file: String,
    aspect: String,
    resolution: u32,
    codec: String,
    bitrate_kbps: u32,
    max_duration_secs: u32,
    loudness_tenths: i16,
    /// The attribution card the file ends on (#442); none in a job queued
    /// before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    card: Option<CardOrder>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    bare: bool,
    /// What the review warned of about the cut and this file, as
    /// `warnings_json` stores it; empty in a job queued before.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    warnings: String,
}

impl OutputOrder {
    /// The order for `target`, in a cut its review says `cut` of.
    fn new(target: &RenderTarget, card: Option<&CardOrder>, cut: &[Gate]) -> Self {
        let gates: Vec<Gate> = cut.iter().chain(&target.gates).copied().collect();
        let preset = &target.preset;
        Self {
            account: target.account.to_string(),
            network: target.network.code().to_owned(),
            file: render_file(target.network),
            aspect: preset.aspect.code().to_owned(),
            resolution: preset.resolution.short_side(),
            codec: preset.codec.code().to_owned(),
            bitrate_kbps: preset.bitrate.kbps(),
            max_duration_secs: preset.max_duration.seconds(),
            loudness_tenths: preset.loudness.tenths(),
            card: card.cloned(),
            bare: target.bare,
            warnings: warnings_json(&gates),
        }
    }

    fn preset(&self) -> Result<RenderPreset, JobFailure> {
        let invalid = |what: &str| JobFailure::unexpected(format!("invalid preset {what}"));
        Ok(RenderPreset {
            aspect: self.aspect.parse().map_err(|_| invalid("aspect"))?,
            resolution: Resolution::from_short_side(self.resolution)
                .ok_or_else(|| invalid("resolution"))?,
            codec: self.codec.parse().map_err(|_| invalid("codec"))?,
            bitrate: Bitrate::from_kbps(self.bitrate_kbps).map_err(|_| invalid("bitrate"))?,
            max_duration: MaxDuration::from_seconds(self.max_duration_secs)
                .map_err(|_| invalid("length"))?,
            loudness: Loudness::from_tenths(self.loudness_tenths)
                .map_err(|_| invalid("loudness"))?,
        })
    }
}

/// What a render job renders: the reviewed plans and the confirmed
/// targets, in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct RenderPayload {
    project: String,
    outputs: Vec<OutputOrder>,
    plans: Vec<CutPlan>,
    /// The files the cut shows that its posts credit (#442).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    credited: Vec<String>,
    /// The graphics its composed scenes are in (#504, as stored); None
    /// with no composed scene.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    graphics: Option<String>,
    /// The excerpts for commentary the cut shows (#479, as stored).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    excerpts: Option<String>,
    /// The World's pictures its composed scenes show (#825): their record
    /// and whether the pose speaks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    shows: Vec<(String, bool)>,
}

/// The targets a render job has finished, by account.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RenderCheckpoint {
    done: Vec<String>,
}

/// How many files a render job has finished, of how many: `(done, total)`.
pub fn render_job_files(job: &Job) -> (usize, usize) {
    let total = serde_json::from_str::<RenderPayload>(job.payload())
        .map_or(0, |payload| payload.outputs.len());
    let done = job
        .checkpoint()
        .and_then(|checkpoint| serde_json::from_str::<RenderCheckpoint>(checkpoint).ok())
        .map_or(0, |checkpoint| checkpoint.done.len());
    (done.min(total), total)
}

/// Whether `job` is at work on the file of `account`, or has it ahead.
pub(crate) fn render_job_writes(job: &Job, account: NetworkAccountId) -> bool {
    let done = job
        .checkpoint()
        .and_then(|checkpoint| serde_json::from_str::<RenderCheckpoint>(checkpoint).ok())
        .unwrap_or_default()
        .done;
    job.state().is_active()
        && render_job_accounts(job).contains(&account)
        && !done.contains(&account.to_string())
}

/// The targets a render job is for.
pub(crate) fn render_job_accounts(job: &Job) -> Vec<NetworkAccountId> {
    serde_json::from_str::<RenderPayload>(job.payload())
        .map(|payload| {
            payload
                .outputs
                .iter()
                .filter_map(|order| id(&order.account).ok())
                .collect()
        })
        .unwrap_or_default()
}

/// The project a render job serves.
#[derive(Deserialize)]
struct ProjectOf {
    project: String,
}

/// The files a render credits, and the card each target's file ends on.
type TargetCards = (Vec<String>, Vec<(NetworkAccountId, CardOrder)>);

impl Bardo {
    pub(crate) fn latest_render_job(&self, project: VideoProjectId) -> Option<Job> {
        let project = project.to_string();
        self.jobs().into_iter().rev().find(|job| {
            job.kind() == JobKind::Render
                && serde_json::from_str::<ProjectOf>(job.payload())
                    .is_ok_and(|of| of.project == project)
        })
    }

    /// The cut of `view` framed for each shape, from the originals, with
    /// the credits its clips show while they play (#442); without the
    /// channel's mark and end card where asked.
    fn cut_plans(
        &self,
        view: &EditorView,
        source: &AttributionSource,
        shapes: impl IntoIterator<Item = (AspectRatio, bool)>,
    ) -> Result<Vec<CutPlan>, RenderError> {
        let mut bare_view = None;
        let mut plans: Vec<CutPlan> = Vec::new();
        for (aspect, bare) in shapes {
            if plans
                .iter()
                .any(|plan| plan.aspect == aspect.code() && plan.bare == bare)
            {
                continue;
            }
            let view = if bare {
                &*bare_view.get_or_insert_with(|| EditorView {
                    timeline: view.timeline.as_ref().map(Timeline::without_channel),
                    ..view.clone()
                })
            } else {
                view
            };
            let plan = timeline_plan(view, &*self.files, aspect, PlanMedia::Originals)
                .map(|plan| source.with_on_screen(plan))
                .ok_or(RenderError::NoCut)?;
            plans.push(CutPlan {
                aspect: aspect.code().to_owned(),
                cut: fingerprint(&plan),
                timing: view.timeline.as_ref().map(cut_timing),
                bare,
                plan,
            });
        }
        Ok(plans)
    }

    /// The fingerprint a render of `view`'s cut in `aspect` would record;
    /// `None` without a cut.
    pub(crate) fn cut_fingerprint(&self, view: &EditorView, aspect: AspectRatio) -> Option<String> {
        let source = self.attribution_source(&view.project).ok()?;
        timeline_plan(view, &*self.files, aspect, PlanMedia::Originals)
            .map(|plan| fingerprint(&source.with_on_screen(plan)))
    }

    /// The attribution card each target's file would end on, and the files
    /// the cut shows that its posts credit (#442). `plans` is the cut in
    /// each shape the targets need.
    fn target_cards(
        &self,
        project: VideoProjectId,
        source: &AttributionSource,
        plans: &[CutPlan],
        targets: &[(NetworkAccountId, Network, RenderPreset, String)],
    ) -> Result<TargetCards, RenderError> {
        // Only the files that carry a credit: a render with nothing to
        // credit keeps none, as renders made before credits did.
        let credited = source.credited(
            &plans
                .first()
                .map(|plan| plan_files(&plan.plan))
                .unwrap_or_default(),
        );
        let credits = source.credits(&credited);
        if credits.card.is_empty() {
            return Ok((credited, Vec::new()));
        }
        let metadata = self.posts_as_shown(project)?;
        let mut cards = Vec::new();
        for (account, network, preset, footer) in targets {
            let draft: Option<VideoMetadataDraft> = metadata
                .iter()
                .find(|metadata| metadata.network == *network)
                .map(|metadata| metadata.draft());
            if needs_card(*network, draft.as_ref(), footer, &credits) {
                cards.push((*account, source.card(&credited, preset.aspect)));
            }
        }
        Ok((credited, cards))
    }

    /// The review of `project`'s cut for every network account of its
    /// channel. Encoders and loudness come after, from `RenderChecks`.
    pub fn render_review(&self, project: VideoProjectId) -> Result<RenderReview, RenderError> {
        let view = self.editor_view(project)?;
        let accounts = self.target_accounts(&view.project)?;
        let renders = self.renders.renders(project)?;
        let render_job = self.latest_render_job(project);
        let format = self.video_format(&view.project)?;
        let settings = self.renders.render_settings(project)?;
        let settings_of = |network: Network| {
            settings
                .iter()
                .find(|(of, _)| *of == network)
                .map(|(_, settings)| *settings)
                .unwrap_or_default()
        };
        let defaults: Vec<RenderPreset> = accounts
            .iter()
            .map(|account| account.render_preset(format))
            .collect();
        let presets: Vec<RenderPreset> = accounts
            .iter()
            .zip(&defaults)
            .map(|(account, preset)| preset.with(&settings_of(account.network)))
            .collect();
        let timeline = view
            .timeline
            .as_ref()
            .filter(|timeline| !timeline.is_empty())
            .ok_or(RenderError::NoCut)?;
        let aspect = timeline.aspect();
        let source = self.attribution_source(&view.project)?;
        let plans = self.cut_plans(
            &view,
            &source,
            std::iter::once((aspect, false)).chain(accounts.iter().zip(&presets).map(
                |(account, preset)| (preset.aspect, goes_bare(account.network, Some(timeline))),
            )),
        )?;
        let (credited, cards) = self.target_cards(
            project,
            &source,
            &plans,
            &accounts
                .iter()
                .zip(&presets)
                .map(|(account, preset)| {
                    (
                        account.id,
                        account.network,
                        *preset,
                        account.details.metadata().description_footer().to_owned(),
                    )
                })
                .collect::<Vec<_>>(),
        )?;
        let block = source.credits(&credited).card;
        let cut = CutFacts {
            duration: view.duration(),
            aspect,
            captions_shown: timeline.captions().shown(),
            has_captions: !timeline.captions().lines().is_empty(),
            lacks_music: view.lacks_music(),
            missing_media: view
                .clips
                .iter()
                .filter(|clip| clip.media == ClipMedia::Missing)
                .count(),
            mix: None,
        };
        let excerpts = view.excerpts.and_then(|excerpts| excerpts.on_cut);
        let commentary = files_shown(excerpts.as_ref().map(|notice| &notice.shown));
        let mut targets: Vec<RenderTarget> = accounts
            .into_iter()
            .zip(presets)
            .zip(defaults)
            .map(|((account, preset), default_preset)| {
                let last = renders
                    .iter()
                    .find(|render| render.account == account.id)
                    .cloned();
                let bare = goes_bare(account.network, Some(timeline));
                let current_cut = plans
                    .iter()
                    .find(|plan| plan.aspect == preset.aspect.code() && plan.bare == bare)
                    .map(|plan| plan.cut.as_str());
                let card = cards
                    .iter()
                    .find(|(of, _)| *of == account.id)
                    .map(|(_, card)| card);
                // A file that ends on a card showing today's block stays
                // current even where the text could now carry it; one that
                // needs a card it lacks, or shows another block, does not. A
                // highlight's card is the user's choice (#709): switched off,
                // the file that ends on it is not what they asked for.
                let card_current =
                    match (card, last.as_ref().and_then(|l| l.credits.card.as_deref())) {
                        (Some(card), Some(shown)) => card.block == shown,
                        (Some(_), None) => false,
                        (None, None) => true,
                        (None, Some(shown)) => {
                            !view.project.is_highlight()
                                && !block.is_empty()
                                && shown == block_fingerprint(&block)
                        }
                    };
                // Only a new render can say what a file shows on the basis of
                // commentary (#479).
                let basis_changed = last.as_ref().is_some_and(|last| {
                    Some(last.cut.as_str()) == current_cut
                        && files_shown(last.excerpts.as_ref()) != commentary
                });
                let file_gone = (last.as_ref())
                    .is_some_and(|last| self.render_file_gone(last, render_job.as_ref()));
                let last_current = last.as_ref().is_some_and(|last| {
                    !file_gone
                        && !basis_changed
                        && Some(last.cut.as_str()) == current_cut
                        && last.preset == preset
                        && last.credits.files == credited
                        && card_current
                });
                let card = card.map(|card| TargetCard {
                    length: card.length(),
                    pages: card.pages.len(),
                });
                let file_only = account.is_file_target();
                RenderTarget {
                    account: account.id,
                    network: account.network,
                    handle: account.details.handle().to_owned(),
                    file_only,
                    preset,
                    default_preset,
                    settings: settings_of(account.network),
                    preselected: false,
                    encoder: None,
                    card,
                    bare,
                    gates: Vec::new(),
                    last_current,
                    file_gone,
                    basis_changed,
                    last,
                }
            })
            .collect();
        preselect(&mut targets, aspect);
        let scene_plan = self.scene_plans.scene_plan(project)?;
        let unchecked_products = scene_plan
            .as_ref()
            .map(|plan| plan.unchecked_products())
            .unwrap_or_default();
        let end_card_waits = self.end_card_waits(project)?;
        let scenes_to_compose = self.scenes_wait_to_compose(project)?;
        let custom_scenes = self.custom_scenes_holding(project)?;
        let custom_holds = crate::CustomHolds::of(custom_scenes.iter().map(|(_, hold)| *hold));
        let three_d_scenes = self.three_d_scenes_holding(project)?;
        let three_d_holds = crate::ThreeDHolds::of(three_d_scenes.iter().map(|(_, hold)| *hold));
        let quick_versions = match &scene_plan {
            Some(plan) => self.quick_three_d(plan)?,
            None => Vec::new(),
        };
        let values_flagged = self.flagged_values(project)?;
        // Of the scenes that wait, those whose picture is gone wait in vain.
        let waiting = match (&scene_plan, scenes_to_compose) {
            (Some(plan), true) => self.scenes_to_compose(&view.project, plan)?,
            _ => Vec::new(),
        };
        let mut scenes_missing_pictures = Vec::new();
        for index in &waiting {
            if let Some(plan) = &scene_plan
                && (self.missing_picture(project, &plan.scenes()[*index])?).is_some()
            {
                scenes_missing_pictures.push(*index);
            }
        }
        let scenes_can_compose = waiting.len() - scenes_missing_pictures.len();
        let composing = self.scenes_busy(project);
        // Counted where there is a clip to see: a scene that waits for one
        // and cannot get it shows nothing.
        let mouths_apart = (view.clips.iter())
            .filter_map(|clip| clip.composed_scene)
            .filter(|scene| scene.mouth_apart && !scenes_missing_pictures.contains(&scene.scene))
            .count();
        let synthetic_reasons =
            self.synthetic_reasons_of(&view.project, timeline, scene_plan.as_ref())?;
        let mut review = RenderReview {
            reuse: view.reuse,
            excerpts,
            pacing: view.pacing,
            synthetic_reasons,
            project,
            loose: view.project.is_loose(),
            cut,
            gates: Vec::new(),
            targets,
            unchecked_products,
            end_card_waits,
            scenes_to_compose,
            custom_holds,
            custom_scenes: custom_scenes.into_iter().map(|(index, _)| index).collect(),
            three_d_holds,
            three_d_scenes: three_d_scenes.into_iter().map(|(index, _)| index).collect(),
            quick_versions,
            values_flagged,
            mouths_apart,
            scenes_missing_pictures,
            scenes_can_compose,
            composing,
            encoders: None,
            end_card: timeline
                .end_card_span()
                .map_or(Duration::ZERO, |(_, length)| length),
            plans,
            credited,
            cards,
        };
        review.regate();
        Ok(review)
    }

    /// Keeps this video's own render settings for `network` (#360), over
    /// the account's or the network's preset; empty ones restore those.
    /// The last file for the network goes out of date when they change it.
    pub fn set_render_settings(
        &self,
        project: VideoProjectId,
        network: Network,
        settings: &PresetOverrides,
    ) -> Result<(), RenderError> {
        self.editor_project(project)?;
        Ok(self
            .renders
            .save_render_settings(project, network, settings)?)
    }

    /// What checking `review` needs, bound to the bundled ffmpeg.
    pub fn render_checks(&self, review: &RenderReview) -> RenderChecks {
        RenderChecks {
            media: Some(Arc::clone(&self.media)),
            ..review.checks()
        }
    }

    /// Queues the render of the chosen targets of a checked review. Refuses
    /// a target the gates block, and a cut that changed since the review
    /// (the user reviews it again).
    pub fn start_render(
        &self,
        review: &RenderReview,
        chosen: &[NetworkAccountId],
    ) -> Result<JobId, RenderError> {
        if !review.is_checked() {
            return Err(RenderError::NotChecked);
        }
        // Read again: the review may be older than the user's checks.
        let unchecked = self
            .scene_plans
            .scene_plan(review.project)?
            .is_some_and(|plan| !plan.unchecked_products().is_empty());
        if unchecked {
            return Err(RenderError::ProductUnchecked);
        }
        if self.end_card_waits(review.project)? {
            return Err(RenderError::EndCardOutOfDate);
        }
        if self.scenes_wait_to_compose(review.project)? {
            return Err(RenderError::ScenesToCompose);
        }
        if self.custom_holds(review.project)?.all() > 0 {
            return Err(RenderError::CustomScenes);
        }
        if self.three_d_holds(review.project)?.all() > 0 {
            return Err(RenderError::ThreeDScenes);
        }
        let targets: Vec<&RenderTarget> = review
            .targets
            .iter()
            .filter(|target| chosen.contains(&target.account))
            .collect();
        if targets.is_empty() {
            return Err(RenderError::NothingChosen);
        }
        if targets.iter().any(|target| !target.can_render()) {
            return Err(RenderError::Blocked);
        }
        if self
            .latest_render_job(review.project)
            .is_some_and(|job| job.state().is_active())
        {
            return Err(RenderError::AlreadyRendering);
        }
        if self
            .export_job(review.project)
            .is_some_and(|job| job.state().is_active())
        {
            return Err(RenderError::Exporting);
        }
        if self.project_uploading(review.project) {
            return Err(RenderError::Uploading);
        }
        let reviewed: Vec<CutPlan> = review
            .plans
            .iter()
            .filter(|plan| targets.iter().any(|target| target.renders(plan)))
            .cloned()
            .collect();
        let view = self.editor_view(review.project)?;
        let source = self.attribution_source(&view.project)?;
        let now = self
            .cut_plans(
                &view,
                &source,
                targets
                    .iter()
                    .map(|target| (target.preset.aspect, target.bare)),
            )
            .map_err(|error| match error {
                RenderError::NoCut => RenderError::CutChanged,
                error => error,
            })?;
        let unchanged = reviewed.iter().all(|plan| {
            now.iter().any(|current| {
                current.aspect == plan.aspect
                    && current.bare == plan.bare
                    && current.cut == plan.cut
            })
        });
        if !unchanged {
            return Err(RenderError::CutChanged);
        }
        // The credits as they are now: a change since the review (a basis
        // declared, the dossier's marks, a post's text) is reviewed again.
        let (credited, cards) = self.target_cards(
            review.project,
            &source,
            &now,
            &targets
                .iter()
                .map(|target| {
                    let footer = self
                        .network_accounts
                        .get(target.account)
                        .ok()
                        .flatten()
                        .map(|account| account.details.metadata().description_footer().to_owned())
                        .unwrap_or_default();
                    (target.account, target.network, target.preset, footer)
                })
                .collect::<Vec<_>>(),
        )?;
        let card_of = |account: NetworkAccountId, cards: &[(NetworkAccountId, CardOrder)]| {
            cards
                .iter()
                .find(|(of, _)| *of == account)
                .map(|(_, card)| card.clone())
        };
        let shown = (view.excerpts.as_ref())
            .and_then(|excerpts| excerpts.on_cut.as_ref())
            .map(|notice| &notice.shown);
        let reviewed_shown = review.excerpts.as_ref().map(|notice| &notice.shown);
        if credited != review.credited
            || files_shown(shown) != files_shown(reviewed_shown)
            || targets.iter().any(|target| {
                card_of(target.account, &cards) != card_of(target.account, &review.cards)
            })
        {
            return Err(RenderError::CutChanged);
        }
        let payload = RenderPayload {
            project: review.project.to_string(),
            outputs: targets
                .iter()
                .map(|target| {
                    OutputOrder::new(
                        target,
                        card_of(target.account, &review.cards).as_ref(),
                        &review.gates,
                    )
                })
                .collect(),
            plans: reviewed,
            credited,
            graphics: self
                .composed_graphics(&view.project)?
                .map(|graphics| graphics.to_json()),
            excerpts: shown.map(ShownExcerpts::to_json),
            shows: self
                .shown_now(view.project.id)?
                .into_iter()
                .map(|link| (link.picture.to_string(), link.speaking))
                .collect(),
        };
        let job = Job::new(self.profile.id, JobKind::Render, to_json(&payload));
        Ok(self.jobs.enqueue(job)?)
    }

    /// The project's rendered files, in `Network::ALL` order.
    pub fn renders(&self, project: VideoProjectId) -> Result<Vec<Render>, RenderError> {
        self.editor_project(project)?;
        Ok(self.renders.renders(project)?)
    }

    /// The project's latest render job.
    pub fn render_job(&self, project: VideoProjectId) -> Option<Job> {
        self.latest_render_job(project)
    }

    /// Where a rendered file is on disk.
    pub fn render_path(&self, render: &Render) -> PathBuf {
        self.files.path(render.project, &render.file)
    }

    /// Where the project's renders stand: how many files match the cut and
    /// presets as they are now, and the latest render job.
    pub fn render_summary(&self, project: VideoProjectId) -> Result<RenderSummary, RenderError> {
        let job = self.latest_render_job(project);
        let review = match self.render_review(project) {
            Ok(review) => review,
            Err(RenderError::NoCut) => {
                return Ok(RenderSummary {
                    has_cut: false,
                    job,
                    ..RenderSummary::default()
                });
            }
            Err(error) => return Err(error),
        };
        let rendered = review.targets.iter().filter(|target| target.last.is_some());
        let current = rendered
            .clone()
            .filter(|target| target.last_current)
            .count();
        let gone = rendered.clone().filter(|target| target.file_gone).count();
        Ok(RenderSummary {
            has_cut: true,
            current,
            outdated: rendered.count() - current - gone,
            gone,
            job,
        })
    }
}

/// What the render review reads, in the interface language.
impl Bardo {
    /// A figure to the tenth, signed: `−14.2`, `+6,3`.
    pub(crate) fn tenths(&self, value: f64) -> String {
        let tenths = (value * 10.0).round() as i64;
        let sign = match tenths {
            ..0 => "\u{2212}",
            0 => "",
            _ if value.is_sign_positive() => "+",
            _ => "",
        };
        let magnitude = tenths.unsigned_abs();
        format!(
            "{sign}{}{}{}",
            magnitude / 10,
            self.text(Text::DecimalSeparator),
            magnitude % 10
        )
    }

    /// A gate as one sentence.
    pub fn gate_text(&self, gate: &Gate) -> String {
        match gate {
            Gate::TooLong { limit } => {
                self.text_with(Text::GateTooLong, &[("limit", &limit.to_string())])
            }
            Gate::NoEncoder(codec) => {
                self.text_with(Text::GateNoEncoder, &[("codec", codec.name())])
            }
            Gate::Reframed { cut, output } => self.text_with(
                match output {
                    AspectRatio::Vertical => Text::GateReframed,
                    AspectRatio::Landscape => Text::GateReframedWide,
                },
                &[("cut", cut.code()), ("output", output.code())],
            ),
            Gate::CaptionsOff => self.text(Text::GateCaptionsOff).into_owned(),
            Gate::NoMusic => self.text(Text::GateNoMusic).into_owned(),
            Gate::MissingMedia(n) => self.text_with(
                Text::counted(*n, Text::GateMissingMediaOne, Text::GateMissingMedia),
                &[("n", &n.to_string())],
            ),
            Gate::Silent => self.text(Text::GateSilent).into_owned(),
            Gate::LoudnessFar { gain } => {
                self.text_with(Text::GateLoudnessFar, &[("gain", &self.tenths(*gain))])
            }
            Gate::PeaksLimited => self.text(Text::GatePeaksLimited).into_owned(),
            Gate::ValuesFlagged(n) => {
                self.text_with(Text::GateValuesFlagged, &[("n", &n.to_string())])
            }
            Gate::StillStretches {
                count,
                longest,
                limit,
            } => self.text_with(
                Text::GateStillStretches,
                &[
                    ("n", &count.to_string()),
                    ("longest", &self.seconds(*longest)),
                    ("limit", &self.short_seconds(*limit)),
                ],
            ),
            Gate::MouthsApart(1) => self.text(Text::GateMouthsApartOne).into_owned(),
            Gate::MouthsApart(n) => self.text_with(Text::GateMouthsApart, &[("n", &n.to_string())]),
            Gate::DepthLeftOut(n) => {
                self.text_with(Text::GateDepthLeftOut, &[("n", &n.to_string())])
            }
            Gate::QuickVersions(n) => {
                self.text_with(Text::GateQuickVersions, &[("n", &n.to_string())])
            }
            Gate::LongForUnverified => self.text(Text::GateLongForUnverified).into_owned(),
        }
    }

    /// A gate in the few words of the attention line (#899): what is wrong,
    /// without what to do about it.
    pub fn gate_short(&self, gate: &Gate) -> String {
        let counted = |text: Text, n: usize| self.text_with(text, &[("n", &n.to_string())]);
        match gate {
            Gate::StillStretches { count, .. } => counted(Text::AttentionStill, *count),
            Gate::DepthLeftOut(n) => counted(Text::AttentionDepth, *n),
            Gate::QuickVersions(n) => counted(Text::AttentionQuick, *n),
            Gate::MouthsApart(n) => counted(Text::AttentionMouths, *n),
            Gate::ValuesFlagged(n) => counted(Text::AttentionValues, *n),
            Gate::NoMusic => self.text(Text::AttentionNoMusic).into_owned(),
            // Short already, or a file's own, which no line names.
            _ => self.gate_text(gate),
        }
    }

    /// A measured loudness: `−14.2 LUFS`, or silent.
    pub fn loudness_text(&self, loudness: &MeasuredLoudness) -> String {
        if loudness.is_silent() {
            self.text(Text::RenderSilent).into_owned()
        } else {
            self.text_with(
                Text::RenderLufs,
                &[("value", &self.tenths(loudness.integrated))],
            )
        }
    }

    /// The same for a figure, whose unit stands apart from its number.
    pub fn loudness_figure(&self, loudness: &MeasuredLoudness) -> (String, Option<&'static str>) {
        if loudness.is_silent() {
            (self.loudness_text(loudness), None)
        } else {
            (self.tenths(loudness.integrated), Some("LUFS"))
        }
    }

    /// The encoder a render uses, and on which chip.
    pub fn encoder_text(&self, encoder: VideoEncoder) -> String {
        let text = if encoder.is_hardware() {
            Text::RenderEncoderHardware
        } else {
            Text::RenderEncoderSoftware
        };
        self.text_with(text, &[("name", encoder.label())])
    }

    /// A rendered file in one line: size, loudness, encoder.
    pub fn render_file_line(&self, render: &Render) -> String {
        let megabytes = render.size_bytes as f64 / 1_000_000.0;
        let size = self.text_with(
            Text::RenderSize,
            &[("value", &self.tenths(megabytes).replace('+', ""))],
        );
        let loudness = render
            .loudness
            .map(|loudness| self.loudness_text(&loudness))
            .unwrap_or_else(|| self.text(Text::RenderSilent).into_owned());
        let encoder = VideoEncoder::from_name(&render.encoder).map_or_else(
            || render.encoder.clone(),
            |encoder| encoder.label().to_owned(),
        );
        self.text_with(
            Text::RenderLastFile,
            &[
                ("size", &size),
                ("loudness", &loudness),
                ("encoder", &encoder),
            ],
        )
    }
}

/// Renders the outputs of a reviewed cut, one file per target.
pub(crate) struct RenderHandler {
    pub(crate) owner: ProfileId,
    pub(crate) renders: Arc<dyn RenderRepository>,
    pub(crate) files: Arc<dyn ProjectFiles>,
    pub(crate) media: Arc<dyn MediaEngine>,
    pub(crate) depths: DepthMaker,
}

/// One output's share of the job's progress, and its cancel.
struct OutputMonitor<'a> {
    cx: &'a JobContext,
    done: usize,
    total: usize,
}

impl Monitor for OutputMonitor<'_> {
    fn should_stop(&self) -> bool {
        self.cx.should_stop()
    }

    fn progress(&self, fraction: f32) {
        let share = (self.done as f32 + fraction.clamp(0.0, 1.0)) / self.total.max(1) as f32;
        self.cx
            .report_progress(Progress::from_permille((share * 1000.0) as u16));
    }
}

fn media_failure(network: &str, error: &MediaError) -> JobFailure {
    JobFailure::new(JobFailureKind::Media, format!("{network}: {error}"))
}

impl RenderHandler {
    /// Renders one output with `encoder`, then with the software encoder
    /// of the same codec if a hardware one fails (a driver too old, a GPU
    /// busy elsewhere). Returns the encoder that made the file.
    fn render_output(
        &self,
        plan: &RenderPlan,
        preset: &RenderPreset,
        encoders: &Encoders,
        destination: &std::path::Path,
        monitor: &OutputMonitor<'_>,
    ) -> Result<VideoEncoder, MediaError> {
        let (width, height) = preset.dimensions();
        let output = |encoder| Output {
            size: FrameSize::new(width, height),
            fps: (FPS, 1),
            encoder,
            video_bitrate: preset.bitrate.kbps() * 1000,
            audio_bitrate: AUDIO_BITRATE,
        };
        let target = LoudnessTarget {
            integrated: preset.loudness.lufs() as f32,
            true_peak: (TRUE_PEAK_CEILING - CODEC_HEADROOM) as f32,
        };
        let best = encoders.best(preset.codec)?;
        match self
            .media
            .render(plan, &output(best), Some(target), destination, monitor)
        {
            Err(MediaError::Failed { .. }) if best.is_hardware() => {
                let software = encoders.software(preset.codec)?;
                self.media
                    .render(plan, &output(software), Some(target), destination, monitor)?;
                Ok(software)
            }
            result => result.map(|()| best),
        }
    }
}

impl RenderHandler {
    /// Makes the depths `plans` draw with that are not there yet (#480),
    /// and leaves out those that cannot be made: how many stills then move
    /// without theirs. `None` when it stops here, to go on later or not.
    fn ready_depths(
        &self,
        project: VideoProjectId,
        plans: &mut [CutPlan],
        cx: &mut JobContext,
    ) -> Option<usize> {
        let mut loaded = LoadedDepth::default();
        let mut left_out = BTreeSet::new();
        for clip in plans.iter_mut().flat_map(|plan| &mut plan.plan.video) {
            let ClipSource::Still(still) = &clip.source else {
                continue;
            };
            let Some(still) = still.file_name().and_then(OsStr::to_str) else {
                continue;
            };
            if clip.depth.is_none() || self.depths.exists(project, still) {
                continue;
            }
            if !left_out.contains(still) {
                if cx.should_stop() {
                    return None;
                }
                let Some(_analyzing) = self.depths.local_models.analyze() else {
                    cx.defer(SystemTime::now() + still_depths::CUT_WAIT);
                    return None;
                };
                match self.depths.make(project, still, &mut loaded) {
                    Ok(()) => continue,
                    Err(failure) => {
                        let detail = failure.detail;
                        tracing::warn!(still, detail, "a still is rendered without its depth");
                        left_out.insert(still.to_owned());
                    }
                }
            }
            clip.depth = None;
        }
        Some(left_out.len())
    }
}

impl JobHandler for RenderHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let mut payload: RenderPayload = parse(payload)?;
        let project: VideoProjectId = id(&payload.project)?;
        let Some(left_out) = self.ready_depths(project, &mut payload.plans, cx) else {
            return Ok(());
        };
        let mut checkpoint: RenderCheckpoint = match cx.checkpoint() {
            Some(text) => parse(text)?,
            None => RenderCheckpoint::default(),
        };
        let total = payload.outputs.len();
        let encoders = self
            .media
            .encoders()
            .map_err(|error| media_failure("ffmpeg", &error))?;
        for order in &payload.outputs {
            if checkpoint.done.contains(&order.account) {
                continue;
            }
            if cx.should_stop() {
                return Ok(());
            }
            let preset = order.preset()?;
            let plan = payload
                .plans
                .iter()
                .find(|plan| plan.aspect == order.aspect && plan.bare == order.bare)
                .ok_or_else(|| JobFailure::unexpected("no plan for the output's frame shape"))?;
            let destination = self.files.path(project, &order.file);
            let monitor = OutputMonitor {
                cx,
                done: checkpoint.done.len(),
                total,
            };
            // The attribution card after the last word (#442).
            let rendered = match &order.card {
                Some(card) => card.appended_to(plan.plan.clone()),
                None => plan.plan.clone(),
            };
            let encoder =
                match self.render_output(&rendered, &preset, &encoders, &destination, &monitor) {
                    Ok(encoder) => encoder,
                    Err(MediaError::Cancelled) => return Ok(()),
                    Err(error) => return Err(media_failure(&order.network, &error)),
                };
            // Its wave, for the stages that play it: of this file and not of
            // the one it replaced. Without it they draw a line.
            let peaks = proxy_name(&order.file, ProxyKind::Audio);
            if let Err(error) = self.files.remove(project, &peaks) {
                tracing::warn!("a render replaced keeps its wave: {error}");
            } else if let Err(error) =
                crate::waves::make_peaks(&*self.files, &*self.media, project, &order.file)
            {
                tracing::warn!("a render's wave was not made: {error}");
            }
            let loudness = self
                .media
                .measure_loudness(&destination, &monitor)
                .ok()
                .map(measured);
            let size_bytes = std::fs::metadata(&destination)
                .map(|metadata| metadata.len())
                .unwrap_or(0);
            let render = Render {
                id: RenderId::new(),
                owner: self.owner,
                project,
                account: id(&order.account)?,
                network: order
                    .network
                    .parse()
                    .map_err(|_| JobFailure::unexpected("unknown network"))?,
                preset,
                file: order.file.clone(),
                encoder: encoder.name().to_owned(),
                duration: rendered.duration().max(Duration::from_millis(1)),
                size_bytes,
                loudness,
                cut: plan.cut.clone(),
                timing: plan.timing.clone(),
                credits: RenderedCredits {
                    files: payload.credited.clone(),
                    card: order.card.as_ref().map(|card| card.block.clone()),
                    card_length: order
                        .card
                        .as_ref()
                        .map_or(Duration::ZERO, CardOrder::length),
                },
                graphics: payload
                    .graphics
                    .as_deref()
                    .and_then(bardo_domain::Graphics::from_json),
                excerpts: payload
                    .excerpts
                    .as_deref()
                    .and_then(ShownExcerpts::from_json),
                shows: payload
                    .shows
                    .iter()
                    .filter_map(|(picture, speaking)| {
                        Some(bardo_domain::ShownLink {
                            picture: id(picture).ok()?,
                            speaking: *speaking,
                        })
                    })
                    .collect(),
                job: Some(cx.id()),
                warnings: warnings_from_json(&order.warnings)
                    .into_iter()
                    .chain((left_out > 0).then_some(Gate::DepthLeftOut(left_out)))
                    .collect(),
                rendered_at: SystemTime::now(),
            };
            self.renders
                .save_render(&render)
                .map_err(|error| JobFailure::unexpected(error.to_string()))?;
            checkpoint.done.push(order.account.clone());
            let progress = Progress::of(checkpoint.done.len() as u64, total as u64);
            cx.save_checkpoint(to_json(&checkpoint), progress)
                .map_err(|error| JobFailure::unexpected(error.to_string()))?;
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::atomic::Ordering;
    use std::time::Instant;

    use bardo_domain::{
        CaptionStyle, JobState, NetworkAccount, NetworkAccountDraft, VideoCodec, VideoProject,
    };
    use bardo_media::ffmpeg::ClipSource;

    use super::*;
    use crate::EditAction;
    use crate::editor::testing::loudness;
    use crate::scenes::tests::{Harness, done, wait_done};

    pub(crate) fn account(
        app: &Bardo,
        project: &VideoProject,
        network: Network,
        draft: NetworkAccountDraft,
    ) -> NetworkAccount {
        app.add_network_account(
            project.channel.unwrap(),
            network,
            NetworkAccountDraft {
                handle: "archives".into(),
                ..draft
            },
        )
        .unwrap()
    }

    /// A drawn Short, cut 16:9, with a YouTube and a Kick account.
    pub(crate) fn rendered_project(
        h: &Harness,
        app: &Bardo,
    ) -> (VideoProject, NetworkAccount, NetworkAccount) {
        let (project, _) = h.drawn_project(app);
        let project = app
            .set_project_format(project.id, Some(bardo_domain::VideoFormat::Short))
            .unwrap();
        let mut editor = app.open_editor(project.id).unwrap();
        assert_eq!(
            editor.aspect(),
            AspectRatio::Vertical,
            "a Short starts 9:16"
        );
        app.edit(&mut editor, EditAction::SetAspect(AspectRatio::Landscape))
            .unwrap();
        let youtube = account(
            app,
            &project,
            Network::YouTube,
            NetworkAccountDraft::default(),
        );
        let kick = account(app, &project, Network::Kick, NetworkAccountDraft::default());
        (project, youtube, kick)
    }

    pub(crate) fn checked(app: &Bardo, project: VideoProjectId) -> RenderReview {
        let review = app.render_review(project).unwrap();
        let found = app.render_checks(&review).run().unwrap();
        review.checked(&found)
    }

    /// Checks the project's cut and renders every account it can; a
    /// video with no account renders every network's file.
    pub(crate) fn render_all(app: &Bardo, project: VideoProjectId) {
        let review = checked(app, project);
        let accounts = review.targets.iter().any(|target| !target.file_only);
        let chosen: Vec<NetworkAccountId> = review
            .renderable()
            .into_iter()
            .filter(|account| !accounts || !target(&review, *account).file_only)
            .collect();
        done(app, app.start_render(&review, &chosen).unwrap());
    }

    /// The review's accounts, leaving out the files no account is behind.
    fn accounts_of(review: &RenderReview) -> Vec<&RenderTarget> {
        review
            .targets
            .iter()
            .filter(|target| !target.file_only)
            .collect()
    }

    pub(crate) fn target(review: &RenderReview, account: NetworkAccountId) -> &RenderTarget {
        review
            .targets
            .iter()
            .find(|target| target.account == account)
            .unwrap()
    }

    #[test]
    fn the_review_lists_every_account_and_holds_rendering_until_checked() {
        let h = Harness::new();
        let app = h.start();
        let (project, youtube, kick) = rendered_project(&h, &app);

        let review = app.render_review(project.id).unwrap();
        assert_eq!(
            accounts_of(&review)
                .iter()
                .map(|target| target.network)
                .collect::<Vec<_>>(),
            [Network::YouTube, Network::Kick]
        );
        let shown = target(&review, youtube.id);
        assert_eq!(
            shown.preset,
            youtube.render_preset(bardo_domain::VideoFormat::Short)
        );
        assert_eq!(shown.handle, "archives");
        assert_eq!(shown.last, None);
        assert!(review.cut.duration > Duration::ZERO);
        assert_eq!(review.cut.aspect, AspectRatio::Landscape);
        assert!(review.cut.captions_shown && review.cut.has_captions);
        assert_eq!(review.cut.mix, None);
        assert!(!review.is_checked());
        assert!(review.renderable().is_empty(), "nothing before the checks");
        assert!(matches!(
            app.start_render(&review, &[youtube.id]),
            Err(RenderError::NotChecked)
        ));

        let review = checked(&app, project.id);
        assert!(review.is_checked());
        assert_eq!(
            review.cut.mix,
            Some(MeasuredLoudness {
                integrated: -20.0,
                true_peak: -8.0
            })
        );
        assert!(review.renderable().contains(&youtube.id));
        assert!(review.renderable().contains(&kick.id));
        // The cut is 16:9: the vertical Short reframes it, Kick does not.
        assert_eq!(
            target(&review, youtube.id).gates,
            [Gate::Reframed {
                cut: AspectRatio::Landscape,
                output: AspectRatio::Vertical
            }]
        );
        assert!(target(&review, kick.id).gates.is_empty());
        assert_eq!(
            target(&review, kick.id).encoder,
            Some(VideoEncoder::OpenH264)
        );
        assert_eq!(review.gates, [Gate::NoMusic]);
    }

    #[test]
    fn a_music_track_muted_while_it_is_empty_wants_no_music() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        assert_eq!(checked(&app, project.id).gates, [Gate::NoMusic]);
        assert!(app.offers_music(project.id).unwrap());

        let mut editor = app.open_editor(project.id).unwrap();
        assert!(editor.view().lacks_music());
        app.edit(
            &mut editor,
            EditAction::SetLane {
                lane: bardo_domain::AudioLane::Music,
                mix: bardo_domain::LaneMix {
                    muted: true,
                    ..Default::default()
                },
            },
        )
        .unwrap();
        assert!(!editor.view().lacks_music());
        assert!(checked(&app, project.id).gates.is_empty());
        assert!(!app.offers_music(project.id).unwrap());
    }

    #[test]
    fn the_ticks_count_what_has_a_box_and_stay_while_the_render_waits() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let [youtube, tiktok, kick] = [Network::YouTube, Network::TikTok, Network::Kick]
            .map(|network| account(&app, &project, network, NetworkAccountDraft::default()).id);
        let mut review = checked(&app, project.id);
        // Free: every account starts ticked, and each tick renders.
        assert_eq!(review.ticked(&[]), [youtube, tiktok, kick]);
        assert_eq!(review.scenes_waited_for(), 0);
        let unticked = [(tiktok, false)];
        assert_eq!(review.ticked(&unticked), [youtube, kick]);

        // What waits holds the render, not the ticks.
        review.scenes_to_compose = true;
        review.scenes_can_compose = 2;
        review.end_card_waits = true;
        review.scenes_missing_pictures = vec![4];
        review.unchecked_products = vec![1];
        assert_eq!(review.ticked(&unticked), [youtube, kick]);
        assert!(review.renderable().is_empty());
        assert_eq!((review.scenes_waited_for(), review.composable()), (5, 3));

        // A network with something in its way has no box: not ticked, even
        // where it was before.
        let kick_target = (review.targets.iter_mut())
            .find(|target| target.account == kick)
            .unwrap();
        kick_target.gates = vec![Gate::NoEncoder(VideoCodec::H264)];
        assert_eq!(review.ticked(&[(kick, true)]), [youtube, tiktok]);
    }

    #[test]
    fn every_network_renders_with_or_without_an_account() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let project = app
            .set_project_format(project.id, Some(bardo_domain::VideoFormat::Short))
            .unwrap();
        // A channel with no account still renders a file for each network.
        let review = checked(&app, project.id);
        assert_eq!(
            review
                .targets
                .iter()
                .map(|target| target.network)
                .collect::<Vec<_>>(),
            Network::ALL
        );
        assert!(review.targets.iter().all(|target| target.file_only));
        assert!(review.targets.iter().all(|target| target.handle.is_empty()));
        // Nothing rendered yet: the first file in the cut's shape (9:16,
        // YouTube Shorts) starts ticked, the others do not.
        let ticked: Vec<Network> = review
            .targets
            .iter()
            .filter(|target| target.preselected)
            .map(|target| target.network)
            .collect();
        assert_eq!(ticked, [Network::YouTube]);
        let tiktok = review
            .targets
            .iter()
            .find(|target| target.network == Network::TikTok)
            .unwrap()
            .account;
        done(&app, app.start_render(&review, &[tiktok]).unwrap());
        let renders = app.renders(project.id).unwrap();
        assert_eq!(renders.len(), 1);
        assert_eq!(renders[0].network, Network::TikTok);
        assert_eq!(renders[0].account, tiktok);
        // Rendered and current: nothing starts ticked any more.
        let review = app.render_review(project.id).unwrap();
        assert!(review.targets.iter().all(|target| !target.preselected));
        // Publish exports the rendered file only, and never uploads it.
        let view = app.export_view(project.id).unwrap();
        assert!(!view.loose);
        assert_eq!(view.targets.len(), 1);
        assert_eq!(view.targets[0].account, tiktok);
        assert!(view.targets[0].file_only);
        assert!(app.upload_review(project.id, Network::TikTok).is_err());

        // An account takes its network over and leads; files stay for the
        // others, unticked.
        let x = account(&app, &project, Network::X, NetworkAccountDraft::default());
        let review = app.render_review(project.id).unwrap();
        assert_eq!(review.targets.len(), Network::ALL.len());
        let of = |network: Network| {
            review
                .targets
                .iter()
                .find(|target| target.network == network)
                .unwrap()
        };
        assert_eq!(of(Network::X).account, x.id);
        assert!(!of(Network::X).file_only);
        let view = app.export_view(project.id).unwrap();
        assert_eq!(
            view.targets
                .iter()
                .map(|target| (target.network, target.file_only))
                .collect::<Vec<_>>(),
            [(Network::TikTok, true), (Network::X, false)],
            "the account, and the file rendered with no account"
        );
        assert!(of(Network::X).preselected);
        assert_eq!(
            of(Network::TikTok).account,
            tiktok,
            "the file is found again"
        );
        assert!(of(Network::TikTok).last_current);
        assert!(!of(Network::YouTube).preselected);
        assert_eq!(
            review
                .targets
                .iter()
                .filter(|target| target.preselected)
                .count(),
            1
        );
    }

    #[test]
    fn a_video_s_own_settings_change_its_render_and_outdate_the_last_file() {
        let h = Harness::new();
        let app = h.start();
        let (project, youtube, kick) = rendered_project(&h, &app);
        render_all(&app, project.id);
        let format = bardo_domain::VideoFormat::Short;
        let review = app.render_review(project.id).unwrap();
        assert!(target(&review, youtube.id).last_current);
        assert_eq!(
            target(&review, youtube.id).default_preset,
            youtube.render_preset(format)
        );

        // YouTube in 16:9 at 720p for this video only.
        let wide = bardo_domain::RenderSettingsDraft {
            aspect: Some(AspectRatio::Landscape),
            resolution: Some(Resolution::Hd720),
            bitrate: "6".into(),
            ..bardo_domain::RenderSettingsDraft::default()
        }
        .validate()
        .unwrap();
        app.set_render_settings(project.id, Network::YouTube, &wide)
            .unwrap();
        let review = checked(&app, project.id);
        let shown = target(&review, youtube.id);
        assert_eq!(shown.settings, wide);
        assert_eq!(shown.default_preset, youtube.render_preset(format));
        assert_eq!(shown.preset, youtube.render_preset(format).with(&wide));
        assert_eq!(shown.size(), (1280, 720));
        assert!(!shown.last_current, "the last file is out of date");
        assert!(shown.preselected);
        assert!(shown.gates.is_empty(), "16:9 needs no reframing now");
        assert!(target(&review, kick.id).last_current, "Kick keeps its own");

        done(&app, app.start_render(&review, &[youtube.id]).unwrap());
        let render = app
            .renders(project.id)
            .unwrap()
            .into_iter()
            .find(|render| render.account == youtube.id)
            .unwrap();
        assert_eq!(render.preset, shown.preset);
        assert!(target(&app.render_review(project.id).unwrap(), youtube.id).last_current);

        // Restoring the defaults puts the account's preset back.
        app.set_render_settings(project.id, Network::YouTube, &PresetOverrides::default())
            .unwrap();
        let review = app.render_review(project.id).unwrap();
        assert_eq!(
            target(&review, youtube.id).preset,
            youtube.render_preset(format)
        );
        assert!(target(&review, youtube.id).settings.is_empty());
        assert!(matches!(
            app.set_render_settings(VideoProjectId::new(), Network::X, &wide),
            Err(RenderError::ProjectNotFound)
        ));
    }

    #[test]
    fn gates_block_a_target_over_its_limit_or_without_an_encoder() {
        let h = Harness::new();
        let app = h.start();
        let (project, youtube, kick) = rendered_project(&h, &app);
        let x = account(
            &app,
            &project,
            Network::X,
            NetworkAccountDraft {
                max_duration: "1".into(),
                ..NetworkAccountDraft::default()
            },
        );
        *h.media.encoders.lock().unwrap() = Some(Encoders {
            working: vec![VideoEncoder::OpenH264],
        });
        let tiktok = account(
            &app,
            &project,
            Network::TikTok,
            NetworkAccountDraft {
                codec: Some(VideoCodec::Hevc),
                ..NetworkAccountDraft::default()
            },
        );

        let review = checked(&app, project.id);
        assert!(target(&review, x.id).gates.contains(&Gate::TooLong {
            limit: MaxDuration::from_seconds(1).unwrap()
        }));
        assert!(
            target(&review, tiktok.id)
                .gates
                .contains(&Gate::NoEncoder(VideoCodec::Hevc))
        );
        assert_eq!(target(&review, tiktok.id).encoder, None);
        let renderable = review.renderable();
        assert!(renderable.contains(&youtube.id) && renderable.contains(&kick.id));
        assert!(!renderable.contains(&x.id) && !renderable.contains(&tiktok.id));
        assert!(matches!(
            app.start_render(&review, &[youtube.id, x.id]),
            Err(RenderError::Blocked)
        ));
        assert!(matches!(
            app.start_render(&review, &[]),
            Err(RenderError::NothingChosen)
        ));
        assert!(app.render_job(project.id).is_none(), "nothing was queued");
    }

    #[test]
    fn the_cut_gates_flag_captions_off_and_a_silent_mix() {
        let h = Harness::new();
        let app = h.start();
        let (project, _, _) = rendered_project(&h, &app);
        let mut editor = app.open_editor(project.id).unwrap();
        app.edit(&mut editor, EditAction::ShowCaptions(false))
            .unwrap();
        *h.media.mix.lock().unwrap() = Some(loudness(f32::NEG_INFINITY, f32::NEG_INFINITY));

        let review = checked(&app, project.id);
        assert!(!review.cut.captions_shown);
        assert_eq!(
            review.gates,
            [Gate::CaptionsOff, Gate::NoMusic, Gate::Silent]
        );
        assert_eq!(
            review.renderable().len(),
            Network::ALL.len(),
            "warnings block nothing"
        );
    }

    #[test]
    fn rendering_makes_one_file_per_chosen_target_in_its_preset() {
        let h = Harness::new();
        let app = h.start();
        let (project, youtube, kick) = rendered_project(&h, &app);
        let review = checked(&app, project.id);

        let job = done(
            &app,
            app.start_render(&review, &[youtube.id, kick.id]).unwrap(),
        );
        assert_eq!(job.kind(), JobKind::Render);

        let calls = h.media.renders();
        assert_eq!(calls.len(), 2);
        let short = &calls[0];
        assert_eq!(short.output.size, FrameSize::new(1080, 1920));
        assert_eq!(short.output.encoder, VideoEncoder::OpenH264);
        assert_eq!(short.output.video_bitrate, 12_000_000);
        assert_eq!(short.output.fps, (FPS, 1));
        let target = short.loudness.unwrap();
        // Half a dB under the ceiling, for what AAC adds.
        assert_eq!((target.integrated, target.true_peak), (-14.0, -1.5));
        assert!(short.destination.ends_with("render-youtube.mp4"));
        // The originals, never the proxies.
        assert!(short.plan.video.iter().all(|clip| match &clip.source {
            ClipSource::Still(path)
            | ClipSource::Video(path)
            | ClipSource::Piece(path)
            | ClipSource::Held { path, .. } => !path.to_string_lossy().contains("proxy-"),
            ClipSource::Black => true,
        }));
        let wide = &calls[1];
        assert_eq!(wide.output.size, FrameSize::new(1920, 1080));
        assert_eq!(wide.output.video_bitrate, 8_000_000);
        assert_ne!(short.plan, wide.plan, "each frame shape has its own plan");

        let renders = app.renders(project.id).unwrap();
        assert_eq!(renders.len(), 2);
        assert_eq!(renders[0].account, youtube.id);
        assert_eq!(renders[0].file, "render-youtube.mp4");
        assert_eq!(renders[0].encoder, "libopenh264");
        assert_eq!(
            renders[0].preset,
            youtube.render_preset(bardo_domain::VideoFormat::Short)
        );
        assert_eq!(renders[0].loudness_on_target(), Some(true));
        assert_eq!(renders[1].network, Network::Kick);

        let again = app.render_review(project.id).unwrap();
        assert!(accounts_of(&again).iter().all(|target| target.last_current));
        let summary = app.render_summary(project.id).unwrap();
        assert_eq!((summary.current, summary.outdated), (2, 0));
    }

    /// A drawn cut whose stills move with depth, none of them read yet: the
    /// editor's job failed at each.
    fn unread_depths(h: &Harness, app: &Bardo) -> (VideoProject, NetworkAccount, NetworkAccount) {
        h.vision.seen.still_fails.store(u32::MAX, Ordering::SeqCst);
        let (project, youtube, kick) = rendered_project(h, app);
        let mut editor = app.open_editor(project.id).unwrap();
        app.edit(
            &mut editor,
            EditAction::VaryMotion {
                strength: bardo_domain::MotionStrength::Medium,
                depth: true,
            },
        )
        .unwrap();
        app.refresh_editor(&mut editor).unwrap();
        wait_done(app, editor.view().depth_job.as_ref().unwrap().id());
        app.refresh_editor(&mut editor).unwrap();
        assert_eq!(editor.view().depths().1, 0);
        h.vision.seen.still_fails.store(0, Ordering::SeqCst);
        (project, youtube, kick)
    }

    #[test]
    fn a_render_reads_the_depths_that_are_missing_once_each() {
        let h = Harness::new();
        let app = h.start();
        let (project, youtube, kick) = unread_depths(&h, &app);
        let review = checked(&app, project.id);
        done(
            &app,
            app.start_render(&review, &[youtube.id, kick.id]).unwrap(),
        );
        let calls = h.media.renders();
        assert_eq!(calls.len(), 2);
        let stills = calls[0].plan.video.len();
        for call in &calls {
            assert!(call.plan.video.iter().all(|clip| clip.depth.is_some()));
        }
        // Two frame shapes show the same stills.
        let read = h.vision.seen.stills_read.load(Ordering::SeqCst);
        assert_eq!(read as usize, stills);
        let renders = app.renders(project.id).unwrap();
        assert!(renders.iter().all(|render| {
            !render
                .warnings
                .iter()
                .any(|warning| matches!(warning, Gate::DepthLeftOut(_)))
        }));
    }

    #[test]
    fn a_still_whose_depth_fails_is_rendered_without_it_and_the_file_says_so() {
        let h = Harness::new();
        let app = h.start();
        let (project, youtube, kick) = unread_depths(&h, &app);
        h.vision.seen.still_fails.store(1, Ordering::SeqCst);
        let review = checked(&app, project.id);
        done(
            &app,
            app.start_render(&review, &[youtube.id, kick.id]).unwrap(),
        );
        for call in h.media.renders() {
            let first = &call.plan.video[0];
            assert!(first.motion.is_some(), "it still moves");
            assert_eq!(first.depth, None);
            assert!(call.plan.video[1..].iter().all(|clip| clip.depth.is_some()));
        }
        for render in app.renders(project.id).unwrap() {
            assert!(render.warnings.contains(&Gate::DepthLeftOut(1)));
        }
        // The file is of this cut all the same.
        let again = app.render_review(project.id).unwrap();
        assert!(accounts_of(&again).iter().all(|target| target.last_current));
    }

    #[test]
    fn a_file_that_is_gone_is_ticked_to_render_again() {
        let h = Harness::new();
        let app = h.start();
        let (project, youtube, kick) = rendered_project(&h, &app);
        let review = checked(&app, project.id);
        done(
            &app,
            app.start_render(&review, &[youtube.id, kick.id]).unwrap(),
        );
        let review = checked(&app, project.id);
        assert!(!target(&review, youtube.id).preselected);
        let file = target(&review, youtube.id).last.clone().unwrap().file;
        h.files.remove(project.id, &file).unwrap();

        let review = checked(&app, project.id);
        let gone = target(&review, youtube.id);
        assert!(gone.file_gone && !gone.last_current && gone.preselected);
        assert_eq!(review.ticked(&[]), [youtube.id], "Kick's is there");
        let summary = app.render_summary(project.id).unwrap();
        assert_eq!((summary.current, summary.outdated, summary.gone), (1, 0, 1));

        done(&app, app.start_render(&review, &[youtube.id]).unwrap());
        let review = app.render_review(project.id).unwrap();
        let back = target(&review, youtube.id);
        assert!(back.last_current && !back.file_gone);
    }

    #[test]
    fn a_cut_changed_after_the_review_is_refused_and_outdates_its_files() {
        let h = Harness::new();
        let app = h.start();
        let (project, youtube, _) = rendered_project(&h, &app);
        let review = checked(&app, project.id);
        done(&app, app.start_render(&review, &[youtube.id]).unwrap());

        let mut editor = app.open_editor(project.id).unwrap();
        app.edit(
            &mut editor,
            EditAction::SetCaptionStyle(CaptionStyle::Punch),
        )
        .unwrap();
        assert!(matches!(
            app.start_render(&review, &[youtube.id]),
            Err(RenderError::CutChanged)
        ));
        let again = app.render_review(project.id).unwrap();
        let shown = target(&again, youtube.id);
        assert!(shown.last.is_some() && !shown.last_current);
        let summary = app.render_summary(project.id).unwrap();
        assert_eq!((summary.current, summary.outdated), (0, 1));
    }

    #[test]
    fn the_review_reads_in_the_interface_language() {
        let h = Harness::new();
        let app = h.start();
        assert_eq!(
            app.gate_text(&Gate::LoudnessFar { gain: 6.34 }),
            "The render changes the mix by +6.3 dB to reach this network's target."
        );
        assert_eq!(
            app.loudness_text(&MeasuredLoudness {
                integrated: -14.16,
                true_peak: -1.5
            }),
            "\u{2212}14.2 LUFS"
        );
        assert_eq!(
            app.loudness_text(&MeasuredLoudness {
                integrated: f64::NEG_INFINITY,
                true_peak: f64::NEG_INFINITY
            }),
            "Silent"
        );
        assert_eq!(
            app.encoder_text(VideoEncoder::Nvenc),
            "NVIDIA NVENC, on the graphics card"
        );
        assert_eq!(
            app.gate_text(&Gate::Reframed {
                cut: AspectRatio::Landscape,
                output: AspectRatio::Vertical
            }),
            "The cut is 16:9; this file is 9:16, each clip through its crop window (centered unless you moved it)."
        );
    }

    #[test]
    fn findings_about_an_earlier_cut_leave_the_review_unchecked() {
        let h = Harness::new();
        let app = h.start();
        let (project, _, _) = rendered_project(&h, &app);
        let review = app.render_review(project.id).unwrap();
        let found = app.render_checks(&review).run().unwrap();
        assert!(review.clone().checked(&found).is_checked());

        let mut editor = app.open_editor(project.id).unwrap();
        app.edit(
            &mut editor,
            EditAction::SetCaptionStyle(CaptionStyle::Punch),
        )
        .unwrap();
        let again = app.render_review(project.id).unwrap();
        assert!(!again.checked(&found).is_checked());
    }

    #[test]
    fn a_failed_render_resumes_without_redoing_finished_files() {
        let h = Harness::new();
        let app = h.start();
        let (project, youtube, _) = rendered_project(&h, &app);
        let tiktok = account(
            &app,
            &project,
            Network::TikTok,
            NetworkAccountDraft {
                codec: Some(VideoCodec::Hevc),
                ..NetworkAccountDraft::default()
            },
        );
        h.media
            .broken_encoders
            .lock()
            .unwrap()
            .push(VideoEncoder::Kvazaar);
        let review = checked(&app, project.id);
        let id = app.start_render(&review, &[youtube.id, tiktok.id]).unwrap();
        let job = wait_done(&app, id);
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(job.failure().unwrap().kind, JobFailureKind::Media);
        assert!(job.failure().unwrap().detail.starts_with("tiktok: "));
        assert_eq!(app.renders(project.id).unwrap().len(), 1);
        assert_eq!(render_job_files(&job), (1, 2));

        h.media.broken_encoders.lock().unwrap().clear();
        app.retry_job(id).unwrap();
        done(&app, id);
        let made: Vec<_> = h
            .media
            .renders()
            .into_iter()
            .filter(|call| call.made)
            .map(|call| call.output.encoder)
            .collect();
        assert_eq!(made, [VideoEncoder::OpenH264, VideoEncoder::Kvazaar]);
        assert_eq!(app.renders(project.id).unwrap().len(), 2);
        assert_eq!(
            render_job_files(&app.render_job(project.id).unwrap()),
            (2, 2)
        );
    }

    #[test]
    fn a_cancelled_render_saves_nothing_and_resumes() {
        let h = Harness::new();
        let app = h.start();
        let (project, youtube, _) = rendered_project(&h, &app);
        let review = checked(&app, project.id);
        h.media.render_hold.store(true, Ordering::SeqCst);
        let id = app.start_render(&review, &[youtube.id]).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while app.render_job(project.id).unwrap().state() != JobState::Running {
            assert!(Instant::now() < deadline, "the render never started");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(matches!(
            app.start_render(&review, &[youtube.id]),
            Err(RenderError::AlreadyRendering)
        ));

        app.cancel_job(id).unwrap();
        assert_eq!(wait_done(&app, id).state(), JobState::Cancelled);
        assert!(app.renders(project.id).unwrap().is_empty());

        h.media.render_hold.store(false, Ordering::SeqCst);
        app.retry_job(id).unwrap();
        done(&app, id);
        assert_eq!(app.renders(project.id).unwrap().len(), 1);
    }

    #[test]
    fn a_failing_gpu_encoder_falls_back_to_software() {
        let h = Harness::new();
        let app = h.start();
        let (project, youtube, _) = rendered_project(&h, &app);
        *h.media.encoders.lock().unwrap() = Some(Encoders {
            working: vec![VideoEncoder::Nvenc, VideoEncoder::OpenH264],
        });
        h.media
            .broken_encoders
            .lock()
            .unwrap()
            .push(VideoEncoder::Nvenc);
        let review = checked(&app, project.id);
        assert_eq!(
            target(&review, youtube.id).encoder,
            Some(VideoEncoder::Nvenc)
        );
        done(&app, app.start_render(&review, &[youtube.id]).unwrap());
        assert_eq!(app.renders(project.id).unwrap()[0].encoder, "libopenh264");
    }

    #[test]
    fn a_project_without_a_cut_has_nothing_to_review() {
        let h = Harness::new();
        let app = h.start();
        let project = h.narrated_project(&app);
        assert!(matches!(
            app.render_review(project.id),
            Err(RenderError::NoCut)
        ));
        let summary = app.render_summary(project.id).unwrap();
        assert!(!summary.has_cut);
    }

    #[test]
    fn plans_have_stable_fingerprints() {
        let plan = RenderPlan {
            video: Vec::new(),
            audio: Vec::new(),
            captions: None,
            skipped: Duration::ZERO,
            credits: Vec::new(),
            extras: Default::default(),
        };
        assert_eq!(fingerprint(&plan), fingerprint(&plan.clone()));
        assert_eq!(fingerprint(&plan).len(), 16);
        let other = RenderPlan {
            captions: Some(bardo_media::ffmpeg::CaptionTrack {
                style: CaptionStyle::Boxed,
                highlight: bardo_domain::CaptionHighlight::Off,
                lines: Vec::new(),
            }),
            ..plan.clone()
        };
        assert_ne!(fingerprint(&plan), fingerprint(&other));
    }

    #[test]
    fn a_moved_project_folder_keeps_its_fingerprint() {
        let plan = |dir: &str, image: &str| RenderPlan {
            video: vec![bardo_media::ffmpeg::VideoClip {
                source: ClipSource::Still(PathBuf::from(dir).join(image)),
                start: Duration::ZERO,
                duration: Duration::from_secs(2),
                framing: bardo_media::ffmpeg::Framing::Fit,
                transition: None,
                motion: None,
                depth: None,
                slowed: None,
                offset: std::time::Duration::ZERO,
                finish: bardo_domain::Finish::None,
            }],
            audio: vec![bardo_media::ffmpeg::AudioTrack {
                clips: vec![bardo_media::ffmpeg::AudioClip {
                    source: PathBuf::from(dir).join("narration-1.mp3"),
                    start: Duration::ZERO,
                    duration: Duration::from_secs(2),
                    at: Duration::ZERO,
                    gain_db: 0.0,
                    fade_in: Duration::ZERO,
                    fade_out: Duration::ZERO,
                    skipped: Duration::ZERO,
                    clocked: false,
                }],
                gain_db: 0.0,
                duck: None,
            }],
            captions: None,
            skipped: Duration::ZERO,
            credits: Vec::new(),
            extras: Default::default(),
        };
        assert_eq!(
            fingerprint(&plan("/home/a/Bardo/projects/p", "scene-1.png")),
            fingerprint(&plan("/mnt/backup/Bardo/projects/p", "scene-1.png")),
        );
        assert_ne!(
            fingerprint(&plan("/home/a/Bardo/projects/p", "scene-1.png")),
            fingerprint(&plan("/home/a/Bardo/projects/p", "scene-2.png")),
        );
    }

    #[test]
    fn a_payload_round_trips_with_its_plans() {
        let order = OutputOrder {
            account: NetworkAccountId::new().to_string(),
            network: "x".into(),
            file: render_file(Network::X),
            aspect: "9:16".into(),
            resolution: 720,
            codec: "h264".into(),
            bitrate_kbps: 6_000,
            max_duration_secs: 140,
            loudness_tenths: -140,
            bare: false,
            card: Some(CardOrder {
                block: "0123456789abcdef".into(),
                pages: vec![crate::attribution::CardPageOrder {
                    lines: vec!["Credits:".into(), "Launch, NASA".into()],
                    millis: 3_000,
                }],
            }),
            warnings: String::new(),
        };
        assert_eq!(
            order.preset().unwrap(),
            Network::X.render_preset(bardo_domain::VideoFormat::Short)
        );
        let payload = RenderPayload {
            project: VideoProjectId::new().to_string(),
            outputs: vec![order],
            plans: Vec::new(),
            credited: vec!["media-launch.mp4".into()],
            graphics: None,
            excerpts: Some("{}".into()),
            shows: Vec::new(),
        };
        let back: RenderPayload = parse(&to_json(&payload)).unwrap();
        assert_eq!(back, payload);
    }
}
