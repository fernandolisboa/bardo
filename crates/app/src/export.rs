//! Export (PRD stories 76-78): the project's Publishing stage. After the
//! render, Claude writes each network's title, description and tags from
//! the script and the account's defaults (the metadata template); the user
//! edits them, and exports a ready-to-post package: one folder per network
//! with its rendered file and a metadata file to copy from, for posting by
//! hand.
//!
//! Each network's limits are domain rules (`bardo_domain::problems`): an
//! export holds only metadata that fits them. When the narrator's voice is
//! a clone or a realistic synthetic voice of a real person, the screen and
//! every metadata file remind the user to apply the network's synthetic-
//! content disclosure when posting.
//!
//! Generating calls Claude and exporting copies large files, so both run
//! as jobs. An export job keeps what the user saw when it started (each
//! network's render and post), writes one network after another and
//! checkpoints each; a cancelled or failed export resumes with the networks
//! left.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bardo_domain::{
    AdPostReview, AdRepository, AdTexts, ApiKey, CaptureVoice, CommercialDisclosure,
    ContentLanguage, Cost, CostPurpose, Credit, DecisionEngineId, Export, ExportFiles,
    ExportRepository, Generation, GenerationId, Job, JobFailure, JobFailureKind, JobId, JobKind,
    LicenceCondition, METADATA_FILE, MetadataProblem, NarrationSource, Network, NetworkAccount,
    NetworkAccountId, Placement, Post, PostCredits, ProfileId, Progress, ProjectFiles, Provider,
    Render, RenderAttribution, RenderId, RenderRepository, RenderedPrompt, RepositoryError,
    SecretStore, SeenHow, Stop, TagPlacement, TemplateKind, TemplateUsed, TemplateValues,
    TemplateVariable, TemplateVersion, TemplateVersionId, TextEffort, TextFormat, TextGenerator,
    TextRequest, UiLanguage, UnseenKind, VideoFormat, VideoMetadata, VideoMetadataDraft,
    VideoProject, VideoProjectId, Visibility, footer_for, package_folder, placement, problems_with,
    titles_to_pick, unacknowledged, video_file_name,
};
use serde::{Deserialize, Serialize};

use crate::ad_briefs::ScriptBrief;
use crate::ad_publishing::AdPublishing;
use crate::ads::{as_data, with_ad_rules, with_ad_texts_rules, with_concept_rules};
use crate::claims_check::{CheckBrief, CheckRun, check_call_ahead, check_posts};
use crate::costs::{BudgetConsent, CostBook, PaidCall, PlannedCall, SpendEstimate};
use crate::decision_engines::DecisionEngines;
use crate::excerpts::Record;
use crate::highlight_videos::with_post_rules;
use crate::jobs::{JobContext, JobHandler, Work};
use crate::render::{RenderError, render_job_writes};
use crate::scenes::{id, parse, to_json};
use crate::scripts::NO_SCRIPT;
use crate::title_pick::{self, TitleOrder};
use crate::{
    Bardo, Catalog, KeyState, MetricsStatus, PublishedPost, ScriptError, TemplateError, Text,
};

/// What Claude answers: one post per network asked for.
const METADATA_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "posts": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": {
          "network": {
            "type": "string",
            "enum": ["youtube", "tiktok", "instagram_reels", "x", "kick"]
          },
          "title": { "type": "string" },
          "description": { "type": "string" },
          "tags": { "type": "array", "items": { "type": "string" } }
        },
        "required": ["network", "title", "description", "tags"],
        "additionalProperties": false
      }
    }
  },
  "required": ["posts"],
  "additionalProperties": false
}"#;

/// What Claude answers where the YouTube title is picked among several
/// (#861): the ones after the first in a field of their own, so a template
/// that asks for one title still gets it in `title`.
fn several_titles_schema() -> String {
    let mut schema: serde_json::Value =
        serde_json::from_str(METADATA_SCHEMA).expect("the metadata schema is JSON");
    let post = &mut schema["properties"]["posts"]["items"];
    post["properties"]["other_titles"] =
        serde_json::json!({ "type": "array", "items": { "type": "string" } });
    post["required"] =
        serde_json::json!(["network", "title", "other_titles", "description", "tags"]);
    schema.to_string()
}

/// What Claude answers for an ad (#283): its posts, and the texts an ad
/// manager asks for.
fn ad_metadata_schema() -> String {
    let mut schema: serde_json::Value =
        serde_json::from_str(METADATA_SCHEMA).expect("the metadata schema is JSON");
    schema["properties"]["ad"] = serde_json::json!({
        "type": "object",
        "properties": {
            "primary_text": { "type": "string" },
            "headline": { "type": "string" }
        },
        "required": ["primary_text", "headline"],
        "additionalProperties": false
    });
    schema["required"] = serde_json::json!(["posts", "ad"]);
    schema.to_string()
}

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("video project not found")]
    ProjectNotFound,
    /// The channel has no network accounts to write or export for.
    #[error("the channel has no network accounts")]
    NoAccounts,
    /// Generation calls this provider, and no key is saved for it.
    #[error("no {0} key saved")]
    MissingKey(Provider),
    /// The model picked for the AI checks cannot do them (#787).
    #[error(transparent)]
    Checker(#[from] crate::CheckerError),
    /// The project's metadata is being generated.
    #[error("metadata is already being generated for this project")]
    Busy,
    /// The generation would reach a provider's budget; the screen asks
    /// before starting it with `BudgetConsent::Confirmed`.
    #[error("over budget")]
    OverBudget(SpendEstimate),
    /// The network has no metadata yet: generate it first.
    #[error("no metadata for this network yet")]
    NoMetadata,
    #[error("no network chosen")]
    NothingChosen,
    /// A chosen network has no render or its metadata breaks its rules.
    #[error("a chosen network cannot be exported")]
    Blocked,
    /// The rendered file of a chosen network is gone (#962): it may go
    /// after the screen was read.
    #[error("the rendered file of a chosen network is gone")]
    FileGone,
    /// An export of this project is running or waiting.
    #[error("the project is already exporting")]
    AlreadyExporting,
    /// The post texts of the video are being reviewed.
    #[error("the post texts are already being reviewed")]
    ReviewBusy,
    /// A render of this project is running or waiting: its files may be
    /// rewritten while they are copied.
    #[error("the project is rendering")]
    Rendering,
    /// Only an ad's post texts are checked against claims.
    #[error("the project is not an ad")]
    NotAnAd,
    /// An ad's review asks for acknowledgements the user did not give.
    #[error("the ad's review is not acknowledged")]
    NotAcknowledged,
    #[error(transparent)]
    Template(#[from] TemplateError),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl From<crate::checker::CheckHeld> for ExportError {
    fn from(held: crate::checker::CheckHeld) -> Self {
        match held {
            crate::checker::CheckHeld::WriterKey => ExportError::MissingKey(Provider::Claude),
            crate::checker::CheckHeld::Checker(error) => ExportError::Checker(error),
        }
    }
}

impl ExportError {
    /// What the Publishing stage says.
    pub fn message(&self) -> Text {
        match self {
            ExportError::ProjectNotFound => Text::ProjectNotFound,
            ExportError::NoAccounts => Text::ExportNoAccounts,
            ExportError::MissingKey(_) => Text::MetadataMissingKey,
            ExportError::Checker(error) => error.message(),
            ExportError::Busy => Text::MetadataBusy,
            ExportError::OverBudget(_) => Text::BudgetReachedTitle,
            ExportError::NoMetadata => Text::MetadataMissing,
            ExportError::NothingChosen => Text::ExportNothingChosen,
            ExportError::Blocked => Text::ExportBlocked,
            ExportError::FileGone => Text::ExportFileGone,
            ExportError::AlreadyExporting => Text::ExportAlreadyRunning,
            ExportError::Rendering => Text::ExportWhileRendering,
            ExportError::ReviewBusy => Text::PostReviewBusy,
            ExportError::NotAnAd => Text::ProjectNotFound,
            ExportError::NotAcknowledged => Text::AdNotAcknowledged,
            ExportError::Template(error) => error.message(),
            ExportError::Repository(_) => Text::ExportNotLoaded,
        }
    }
}

impl From<ScriptError> for ExportError {
    /// The project lookups are shared with scripts; only these come back.
    fn from(error: ScriptError) -> Self {
        match error {
            ScriptError::Repository(error) => ExportError::Repository(error),
            ScriptError::Template(error) => ExportError::Template(error),
            _ => ExportError::ProjectNotFound,
        }
    }
}

impl From<RenderError> for ExportError {
    fn from(error: RenderError) -> Self {
        match error {
            RenderError::Repository(error) => ExportError::Repository(error),
            _ => ExportError::ProjectNotFound,
        }
    }
}

/// Why a network cannot be exported now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportBlock {
    /// Nothing rendered for its account yet.
    NoRender,
    /// Its rendered file was moved or deleted (#962): the network renders
    /// again first.
    FileGone,
    /// No metadata generated yet.
    NoMetadata,
    /// The metadata breaks the network's rules.
    Problems,
    /// The render shows what its posts must credit, and neither ends on an
    /// attribution card for it nor has room in the text (#442): the text is
    /// shortened, or the network rendered again.
    Credits,
    /// A render is writing its file again, or has it ahead (#962).
    Rendering,
}

/// One network account of the channel at the Publishing stage.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportTarget {
    /// The excerpts for commentary its rendered file shows (#479).
    pub excerpts: Option<crate::ExcerptsNotice>,
    pub account: NetworkAccountId,
    pub network: Network,
    /// Empty for a file target.
    pub handle: String,
    /// No account stands behind this network (#341, #360): it exports a
    /// file the user posts, and is never uploaded or linked.
    pub file_only: bool,
    /// The account's default visibility, written in the metadata file.
    pub visibility: Visibility,
    /// The account's description footer, added to the text.
    pub footer: String,
    /// The chapter lines the description gets (a long video's YouTube
    /// post), between the text and the footer.
    pub chapters: Option<String>,
    /// The thumbnail picture in the project folder that goes with the
    /// post (a long video's YouTube post).
    pub thumbnail: Option<String>,
    /// The file last rendered for this account.
    pub render: Option<Render>,
    /// Whether `render` was made from the cut and preset as they are now,
    /// and its file is there.
    pub render_current: bool,
    /// The file of `render` was moved or deleted (#962); not while a render
    /// is writing it again.
    pub file_gone: bool,
    /// A render is writing its file again, or has it ahead: what the file
    /// is now says nothing of what will be exported (#962).
    pub rendering: bool,
    pub metadata: Option<VideoMetadata>,
    /// What in the metadata breaks the network's rules.
    pub problems: Vec<MetadataProblem>,
    /// The network's last export.
    pub last: Option<Export>,
    /// Whether `last` holds the render and post as they are now.
    pub last_current: bool,
    /// The post the user linked for this network, with its metrics.
    pub posted: Option<PublishedPost>,
    /// What the post credits (#442) and where it goes (#709), in the
    /// video's language; empty when there is nothing to credit or say.
    pub credits: PostCredits,
    /// The fingerprint of the block the render's attribution card shows,
    /// if it ends on one.
    pub card: Option<String>,
    /// The video's language, which the credits are written in.
    pub language: ContentLanguage,
    /// The conditions of the licences of what the render shows, shown
    /// before publishing.
    pub conditions: Vec<LicenceCondition>,
    /// What a custom bank's description read each licence the render
    /// shows as (#443), shown before publishing so a wrong mapping is
    /// caught before the post.
    pub claims: Vec<LicenceClaim>,
    /// The render shows a file credited when it was rendered that has no
    /// credit now (its declared import was removed): no post can carry
    /// it, so it renders again first.
    pub lost_credit: bool,
}

/// A licence a custom bank's description mapped (#443): the asset's
/// title, the description that read it, the bank's own value and the
/// licence Bardo took it as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LicenceClaim {
    pub title: String,
    pub description: String,
    pub version: String,
    pub value: String,
    pub licence: bardo_domain::LicenceCode,
}

/// The conditions of the licences of what `attribution` credits, and the
/// licences a custom bank's description read, each once.
pub(crate) fn licences_shown(
    attribution: &RenderAttribution,
) -> (Vec<LicenceCondition>, Vec<LicenceClaim>) {
    let mut conditions: Vec<LicenceCondition> = Vec::new();
    let mut claims: Vec<LicenceClaim> = Vec::new();
    for record in attribution.credits.iter().filter_map(Credit::record) {
        for condition in &record.conditions {
            if !conditions.contains(condition) {
                conditions.push(*condition);
            }
        }
        if let Some(mapping) = &record.mapping {
            let claim = LicenceClaim {
                title: record.title.clone(),
                description: mapping.description.clone(),
                version: mapping.version.clone(),
                value: mapping.raw_value.clone(),
                licence: record.licence,
            };
            if !claims.contains(&claim) {
                claims.push(claim);
            }
        }
    }
    (conditions, claims)
}

impl ExportTarget {
    /// Where the credits go with the post as `draft` writes it.
    pub fn placement_for(&self, draft: &VideoMetadataDraft) -> Placement {
        if self.lost_credit {
            return Placement::Missing;
        }
        placement(
            self.network,
            Some(draft),
            &self.footer,
            &self.credits,
            self.card.as_deref(),
        )
    }

    /// Where the credits go with the post as it is now.
    pub fn placement(&self) -> Placement {
        match &self.metadata {
            Some(metadata) => self.placement_for(&metadata.draft()),
            None if self.lost_credit => Placement::Missing,
            None => placement(
                self.network,
                None,
                &self.footer,
                &self.credits,
                self.card.as_deref(),
            ),
        }
    }

    /// The footer a post written as `draft` is composed with: the
    /// account's, then the credits or the line that points at the card.
    pub fn footer_for(&self, draft: &VideoMetadataDraft) -> String {
        footer_for(
            self.network,
            draft,
            &self.footer,
            &self.credits,
            &self.placement_for(draft),
            self.language,
        )
    }

    /// The post as the network would take it now.
    pub fn post(&self) -> Option<Post> {
        self.metadata.as_ref().map(|metadata| {
            let footer = self.footer_for(&metadata.draft());
            metadata.post_with(self.chapters.as_deref(), &footer, self.visibility)
        })
    }

    /// What keeps the network from exporting, first thing first.
    pub fn block(&self) -> Option<ExportBlock> {
        if self.render.is_none() {
            Some(ExportBlock::NoRender)
        } else if self.file_gone {
            Some(ExportBlock::FileGone)
        } else if self.metadata.is_none() {
            Some(ExportBlock::NoMetadata)
        } else if !self.problems.is_empty() {
            Some(ExportBlock::Problems)
        } else if self.placement() == Placement::Missing {
            Some(ExportBlock::Credits)
        } else if self.rendering {
            Some(ExportBlock::Rendering)
        } else {
            None
        }
    }

    pub fn can_export(&self) -> bool {
        self.block().is_none()
    }

    /// Whether its file is there to export and shows an earlier cut or
    /// preset: it exports as it is, once the user saw that (#962).
    pub fn render_outdated(&self) -> bool {
        self.render.is_some() && !self.file_gone && !self.rendering && !self.render_current
    }

    /// Whether its file is gone and still wanted (#962): one exported as it
    /// is now, or whose post is up, is not.
    pub fn misses_file(&self) -> bool {
        self.file_gone && !self.last_current && self.posted.is_none()
    }

    /// Whether the user may link a post: there is an export to have
    /// posted.
    pub fn can_mark_posted(&self) -> bool {
        self.last.is_some()
    }
}

/// What a long video's YouTube post could have and does not (#856). It
/// holds nothing back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostLack {
    Thumbnail,
    Chapters,
}

impl PostLack {
    /// What the post goes without, as a sentence.
    pub fn text(self) -> Text {
        match self {
            PostLack::Thumbnail => Text::PostLacksThumbnail,
            PostLack::Chapters => Text::PostLacksChapters,
        }
    }

    /// The same in the few words of the attention line (#899).
    pub fn short(self) -> Text {
        match self {
            PostLack::Thumbnail => Text::AttentionNoThumbnail,
            PostLack::Chapters => Text::AttentionNoChapters,
        }
    }

    /// What leads to its card.
    pub fn go(self) -> Text {
        match self {
            PostLack::Thumbnail => Text::PostGoToThumbnail,
            PostLack::Chapters => Text::PostGoToChapters,
        }
    }
}

/// The project's Publishing stage: every network account and where its
/// metadata and export stand.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportView {
    pub project: VideoProjectId,
    /// A loose video (#341): no channel, so nothing it exports uploads.
    pub loose: bool,
    /// The channel's network accounts, and the networks with no account
    /// that have a rendered file (#360), in `Network::ALL` order.
    pub targets: Vec<ExportTarget>,
    /// Whether the narrator's voice, or what the cut shows, needs a
    /// synthetic-content disclosure.
    pub disclosure: bool,
    /// The narrator's voice (or a performed clip) needs the disclosure:
    /// the review's voice notice shows only then (#444).
    pub voice_disclosure: bool,
    /// Why the cut turns the disclosure on in a video of *Real facts*
    /// (#444): the review shows them beside it.
    pub synthetic_reasons: Vec<bardo_domain::SyntheticReason>,
    /// How much of the cut shows someone else's material (#444); `None`
    /// when nothing of it does.
    pub reuse: Option<crate::ReuseNotice>,
    /// The rendered files whose excerpt record can be saved (#479).
    pub records: Vec<crate::KeptRecord>,
    /// The video is much like its channel's last ones (#476). Its notice
    /// never blocks.
    pub variety: Option<crate::VarietyNotice>,
    /// The project's latest metadata job.
    pub metadata_job: Option<Job>,
    /// The networks whose texts that job is writing now.
    pub writing: Vec<Network>,
    /// The project's latest export job.
    pub export_job: Option<Job>,
    /// The template version the next generation uses.
    pub template: TemplateVersion,
    /// The video is a long one, whose titles YouTube Studio can test
    /// against each other (#861).
    pub long: bool,
    /// What its YouTube post still lacks (#856), posted or not.
    pub lacks: Vec<PostLack>,
    /// What generating the metadata would cost.
    pub estimate: SpendEstimate,
    /// What writing the texts of one network again would cost (*Write this
    /// one again*); empty when a single network has texts, which writing
    /// all of them again already is.
    pub one_estimates: Vec<(Network, SpendEstimate)>,
    /// What the current metadata cost, once generated: every writing that
    /// some network's texts still come from.
    pub metadata_cost: Option<Cost>,
    /// The project's folder under the export root.
    pub package: String,
    /// Where metrics syncing stands for the project's posts.
    pub metrics: MetricsStatus,
    /// An ad's publishing (#282); `None` for any other project.
    pub ad: Option<AdPublishing>,
    /// What the AI review of the post texts found (#796); `None` before any
    /// is written. It never blocks.
    pub texts_review: Option<crate::PostTextsReview>,
    /// Whether `estimate` holds the review that follows the writing of the
    /// texts by itself.
    pub review_follows: bool,
}

impl ExportView {
    /// What the rendered files show of excerpts for commentary (#479),
    /// once for the networks whose files show the same.
    pub fn excerpts(&self) -> Vec<(Vec<Network>, &crate::ExcerptsNotice)> {
        let mut notices: Vec<(Vec<Network>, &crate::ExcerptsNotice)> = Vec::new();
        for target in &self.targets {
            let Some(notice) = &target.excerpts else {
                continue;
            };
            match (notices.iter_mut()).find(|(_, known)| known.says_as(notice)) {
                Some((networks, _)) => networks.push(target.network),
                None => notices.push((vec![target.network], notice)),
            }
        }
        notices
    }

    /// What the stage says YouTube's post lacks (#856): nothing once it is
    /// up, where the user may have given it both.
    pub fn lacks_to_say(&self) -> &[PostLack] {
        let up = (self.targets.iter())
            .filter(|target| target.network == Network::YouTube)
            .filter_map(|target| target.posted.as_ref())
            .any(|post| post.publication.is_posted());
        if up { &[] } else { &self.lacks }
    }

    /// The networks the user may pick: those with nothing in the way.
    pub fn exportable(&self) -> Vec<Network> {
        self.targets
            .iter()
            .filter(|target| target.can_export())
            .map(|target| target.network)
            .collect()
    }

    /// Where the exports stand: how many networks have a render, how many
    /// are exported as they are now, and the latest export job.
    pub fn summary(&self) -> ExportSummary {
        let rendered = self.targets.iter().filter(|t| t.render.is_some());
        let to_post = (rendered.clone()).filter(|t| !t.last_current && t.posted.is_none());
        ExportSummary {
            rendered: rendered.clone().count(),
            exported: rendered.clone().filter(|t| t.last_current).count(),
            outdated: rendered
                .filter(|t| t.last.is_some() && !t.last_current)
                .count(),
            gone: self.targets.iter().filter(|t| t.misses_file()).count(),
            to_render: match to_post.clone().all(ExportTarget::render_outdated) {
                true => to_post.count(),
                false => 0,
            },
            job: self.export_job.clone(),
        }
    }

    /// The generation the networks' metadata came from, if any.
    pub fn generation(&self) -> Option<&Generation> {
        self.targets
            .iter()
            .find_map(|target| target.metadata.as_ref())
            .map(VideoMetadata::generation)
    }
}

/// Where a project's exports stand, for its Publishing stage.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExportSummary {
    /// Networks with a rendered file on record, there or gone.
    pub rendered: usize,
    /// Of those, exported as they are now.
    pub exported: usize,
    /// Exported from an earlier render or metadata.
    pub outdated: usize,
    /// Networks that miss their rendered file (#962): it is gone, not in an
    /// export as it is now, and no post of it is up.
    pub gone: usize,
    /// The networks left to post, once every one of them has a file of an
    /// earlier cut or preset; none while one is ready.
    pub to_render: usize,
    /// The project's latest export job.
    pub job: Option<Job>,
}

/// A writing of post texts, ready to be priced or queued.
struct MetadataOrder {
    template: TemplateVersion,
    rendered: RenderedPrompt,
    brief: Option<ScriptBrief>,
    titles: Option<TitleOrder>,
    calls: Vec<PlannedCall>,
    review_follows: bool,
}

/// The metadata job's payload: the rendered prompt, where it came from,
/// and the networks it writes for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct MetadataPayload {
    project: String,
    template: String,
    template_number: u32,
    instructions: String,
    prompt: String,
    networks: Vec<String>,
    /// What an ad's post texts are checked against once written (#282).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    check: Option<CheckBrief>,
    /// When the ad's brief last changed, in Unix milliseconds.
    #[serde(default, skip_serializing_if = "is_zero")]
    brief_at: u64,
    /// The answer also holds the ad's texts for an ad manager (#283).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    ad_texts: bool,
    /// The YouTube post brings titles to pick from (#861); `None` for an
    /// ad, a highlight and a job queued before there were any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    titles: Option<TitleOrder>,
}

/// The networks whose texts `job` writes, while it runs.
fn being_written(job: &Job) -> Vec<Network> {
    if !job.state().is_active() {
        return Vec::new();
    }
    let payload = serde_json::from_str::<MetadataPayload>(job.payload());
    let networks = payload.map(|payload| payload.networks).unwrap_or_default();
    (networks.iter())
        .filter_map(|code| code.parse().ok())
        .collect()
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

impl MetadataPayload {
    fn template(&self) -> Result<TemplateUsed, JobFailure> {
        Ok(TemplateUsed {
            id: id::<TemplateVersionId>(&self.template)?,
            number: self.template_number,
        })
    }
}

/// What Claude answers, as the schema says.
#[derive(Deserialize)]
struct Answer {
    posts: Vec<AnsweredPost>,
    #[serde(default)]
    ad: Option<AnsweredAd>,
}

#[derive(Deserialize)]
struct AnsweredAd {
    primary_text: String,
    headline: String,
}

#[derive(Deserialize)]
struct AnsweredPost {
    network: String,
    title: String,
    #[serde(default)]
    other_titles: Vec<String>,
    description: String,
    tags: Vec<String>,
}

/// Whether the export job `payload` copies the picture `file`.
pub(crate) fn exports_thumbnail(payload: &str, file: &str) -> bool {
    serde_json::from_str::<ExportPayload>(payload).is_ok_and(|payload| {
        payload
            .orders
            .iter()
            .any(|order| order.thumbnail.as_deref() == Some(file))
    })
}

/// One network of an export job: what to copy and write, and what it was
/// made from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ExportOrder {
    network: String,
    account: String,
    render: String,
    render_file: String,
    video_file: String,
    /// The metadata file's text, in the language of the screen it was
    /// exported from.
    metadata: String,
    post: String,
    /// The video file of the network's last export, removed when the new
    /// one has another name.
    previous: Option<String>,
    /// The thumbnail picture in the project folder, copied in as
    /// `thumbnail.jpg`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    thumbnail: Option<String>,
    /// The excerpt record (#479), written as `excerpts.txt`; `None` for a
    /// render that shows no excerpt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    excerpts: Option<String>,
    /// What an ad's export was reviewed with, kept with the export.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ad: Option<OrderReview>,
}

/// What an ad's export of one network was reviewed with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct OrderReview {
    disclosure: String,
    acknowledged: Vec<String>,
}

/// The excerpt record's name in a network's export folder (#479).
pub(crate) const EXCERPTS_FILE: &str = "excerpts.txt";

/// The thumbnail's name in a network's export folder.
const THUMBNAIL_FILE: &str = "thumbnail.jpg";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ExportPayload {
    project: String,
    package: String,
    /// When the job was queued, in Unix milliseconds: a network exported
    /// after it (by a newer job) is not overwritten when this one is
    /// retried.
    #[serde(default)]
    queued_at: u64,
    orders: Vec<ExportOrder>,
}

/// The networks an export job has written, by network code.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct ExportCheckpoint {
    done: Vec<String>,
}

/// How many networks an export job has written, of how many.
pub fn export_job_networks(job: &Job) -> (usize, usize) {
    let total = serde_json::from_str::<ExportPayload>(job.payload())
        .map_or(0, |payload| payload.orders.len());
    let done = job
        .checkpoint()
        .and_then(|checkpoint| serde_json::from_str::<ExportCheckpoint>(checkpoint).ok())
        .map_or(0, |checkpoint| checkpoint.done.len());
    (done.min(total), total)
}

/// The project a metadata or export job serves.
#[derive(Deserialize)]
struct ProjectOf {
    project: String,
}

pub(crate) fn unix_millis(time: SystemTime) -> u64 {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

/// What an export was made from, besides its render: the post, whether
/// the disclosure reminder was written with it, and the thumbnail.
fn export_stamp(
    post: &Post,
    disclosure: bool,
    thumbnail: Option<&str>,
    ad: Option<&AdPublishing>,
    record: Option<&Record>,
) -> String {
    let mut stamp = post.fingerprint();
    if disclosure {
        stamp.push_str("+disclosure");
    }
    if let Some(thumbnail) = thumbnail {
        stamp.push_str("+thumbnail:");
        stamp.push_str(thumbnail);
    }
    if let Some(ad) = ad {
        stamp.push('+');
        stamp.push_str(&ad.stamp());
    }
    if let Some(record) = record {
        stamp.push_str("+excerpts:");
        stamp.push_str(&record.stamp);
    }
    stamp
}

/// Whether two file names name the same file on Windows, whose names
/// ignore case: a title changed only in case keeps the same file.
pub(crate) fn same_file_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn unexpected(error: impl std::fmt::Display) -> JobFailure {
    JobFailure::unexpected(error.to_string())
}

/// The Claude call that writes the metadata from `rendered`.
pub(crate) fn metadata_call(rendered: &RenderedPrompt) -> PlannedCall {
    PlannedCall::new(Provider::Claude, CostPurpose::Metadata, 1)
        .with_prompt(&rendered.instructions, &rendered.prompt)
}

/// One account as the metadata template's networks list describes it to
/// Claude, in English: its fields and limits, language and default tags.
fn network_line(account: &NetworkAccount, language: &str) -> String {
    let rules = account.network.metadata_rules();
    let mut parts = Vec::new();
    match rules.title {
        Some(limit) => parts.push(format!("title up to {limit} characters")),
        None => parts.push("no title (leave it empty)".to_owned()),
    }
    match (rules.text, rules.title) {
        (Some(limit), Some(_)) => parts.push(format!("description up to {limit} characters")),
        (Some(limit), None) => parts.push(format!(
            "caption (the description field) up to {limit} characters, hashtags included"
        )),
        (None, _) => parts.push("no description (leave it empty)".to_owned()),
    }
    let tags = match (rules.tags, rules.max_tags, rules.max_tag_chars) {
        (TagPlacement::Field, _, Some(chars)) => {
            format!("tags in a field of their own, up to {chars} characters in all")
        }
        (TagPlacement::Field, Some(count), None) => format!("up to {count} tags"),
        (TagPlacement::Hashtags, Some(count), _) => {
            format!("up to {count} tags, posted as hashtags at the end of the caption")
        }
        _ => "a few tags, posted as hashtags at the end of the caption".to_owned(),
    };
    parts.push(tags);
    parts.push(format!("written in {language}"));
    let metadata = account.details.metadata();
    if !metadata.tags().is_empty() {
        parts.push(format!(
            "account's default tags: {}",
            metadata.tags().join(", ")
        ));
    }
    let footer = metadata.description_footer().chars().count();
    if footer > 0 && rules.text.is_some() {
        parts.push(format!("the account adds a footer of {footer} characters"));
    }
    let handle = account.details.handle();
    if handle.is_empty() {
        // A loose video's file target: no account stands behind it.
        return format!("- {}: {}.", account.network.code(), parts.join("; "));
    }
    format!(
        "- {} (@{}): {}.",
        account.network.code(),
        handle,
        parts.join("; ")
    )
}

/// A length as `m:ss`.
fn clock(length: Duration) -> String {
    let seconds = length.as_secs_f64().round() as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Runs metadata jobs.
pub(crate) struct MetadataHandler {
    pub(crate) owner: ProfileId,
    pub(crate) exports: Arc<dyn ExportRepository>,
    /// Where an ad's check of its post texts is kept.
    pub(crate) ads: Arc<dyn AdRepository>,
    /// What picks a title among several.
    pub(crate) engines: DecisionEngines,
    pub(crate) text: Arc<dyn TextGenerator>,
    pub(crate) secrets: Arc<dyn SecretStore>,
    pub(crate) costs: CostBook,
}

impl JobHandler for MetadataHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        self.generate(payload, cx.id(), &cx.stop())
    }
}

impl MetadataHandler {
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

    /// Generates the metadata `job` asked for, saves it in place of the
    /// networks' metadata and, for an ad, checks its post texts against
    /// the brief's claims (#282). A run again after the texts were saved
    /// pays for the check alone, and for nothing once both are done.
    fn generate(&self, payload: &str, job: JobId, stop: &Stop) -> Result<(), JobFailure> {
        let payload: MetadataPayload = parse(payload)?;
        let project: VideoProjectId = id(&payload.project)?;
        let check = payload.check.clone();
        let brief_at = crate::claims_check::from_millis(payload.brief_at);
        self.write(payload, project, job, stop)?;
        let Some(check) = check else {
            return Ok(());
        };
        let run = CheckRun {
            owner: self.owner,
            text: &*self.text,
            costs: &self.costs,
            secrets: &*self.secrets,
        };
        check_posts(
            &*self.ads,
            &*self.exports,
            &run,
            project,
            &check,
            brief_at,
            job,
            stop,
        )
    }

    /// Writes the metadata `payload` asks for, unless this job saved it
    /// already.
    fn write(
        &self,
        payload: MetadataPayload,
        project: VideoProjectId,
        job: JobId,
        stop: &Stop,
    ) -> Result<(), JobFailure> {
        // An earlier attempt may have saved and stopped before the queue
        // recorded it as done.
        let saved = self.exports.video_metadata(project).map_err(unexpected)?;
        if saved
            .iter()
            .any(|metadata| metadata.generation().job == Some(job))
        {
            return Ok(());
        }

        let key = self.key()?;
        let request = TextRequest {
            model: bardo_domain::TextModel::Main,
            effort: TextEffort::Everyday,
            answer_tokens: None,
            instructions: payload.instructions.clone(),
            prompt: payload.prompt.clone(),
            images: Vec::new(),
            format: TextFormat::Json {
                schema: if payload.ad_texts {
                    ad_metadata_schema()
                } else if payload.titles.is_some() {
                    several_titles_schema()
                } else {
                    METADATA_SCHEMA.to_owned()
                },
            },
        };
        let paid_call = PlannedCall::text(CostPurpose::Metadata, &request);
        let generated = {
            let _paying = self.costs.paying_for_project(job, &paid_call, project)?;
            self.text
                .generate_until(&key, &request, stop)
                .map_err(|failure| {
                    // An answer that was lost or cut may still have been billed.
                    self.costs
                        .record_failed_for_project(&failure, &paid_call, Some(job), project);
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
                purpose: CostPurpose::Metadata,
                usage: generated.usage.into(),
                job: Some(job),
                reported: None,
            },
            project,
        );
        let not_usable = |detail: String| {
            JobFailure::new(
                JobFailureKind::UnexpectedAnswer,
                format!("Claude: the metadata is not usable ({detail})"),
            )
        };
        let answer: Answer =
            serde_json::from_str(&generated.text).map_err(|e| not_usable(e.to_string()))?;
        let now = SystemTime::now();
        let generation = Generation {
            id: GenerationId::new(),
            owner: self.owner,
            project,
            provider: generated.provider,
            model: generated.model,
            template: payload.template()?,
            instructions: payload.instructions,
            prompt: payload.prompt,
            output: generated.text,
            usage: generated.usage,
            generated_at: now,
            job: Some(job),
        };
        // The first post for each network asked for; others are ignored.
        let metadata: Vec<VideoMetadata> = payload
            .networks
            .iter()
            .filter_map(|code| {
                let network: Network = code.parse().ok()?;
                let post = answer.posts.iter().find(|post| post.network == *code)?;
                let titles = if payload.titles.is_some() && network == Network::YouTube {
                    let written = [std::slice::from_ref(&post.title), &post.other_titles].concat();
                    titles_to_pick(network, &written)
                } else {
                    Vec::new()
                };
                Some(
                    VideoMetadata::generated(
                        network,
                        VideoMetadataDraft {
                            title: titles.first().unwrap_or(&post.title).clone(),
                            description: post.description.clone(),
                            tags: post.tags.clone(),
                        },
                        generation.clone(),
                        now,
                    )
                    .offering(titles),
                )
            })
            .collect();
        if metadata.is_empty() {
            return Err(not_usable("no post for any network asked".to_owned()));
        }
        // Before the posts, whose saving marks the job's text as written.
        if payload.ad_texts
            && let Some(ad) = &answer.ad
        {
            self.ads
                .save_ad_texts(project, &AdTexts::new(&ad.primary_text, &ad.headline))
                .map_err(unexpected)?;
        }
        self.exports
            .save_video_metadata(&metadata)
            .map_err(unexpected)?;
        // The texts are safe by now: a pick that fails loses none of them.
        if let Some(order) = &payload.titles
            && let Some(post) = metadata.iter().find(|post| !post.titles().is_empty())
        {
            self.pick_title(order, post, job, stop);
        }
        Ok(())
    }

    /// Has the engine `order` names pick the title `post` goes with. The
    /// first one written stays when it cannot say, or when the user
    /// changed the post in the meantime.
    fn pick_title(&self, order: &TitleOrder, post: &VideoMetadata, job: JobId, stop: &Stop) {
        let Some(engine) = &order.engine else {
            return;
        };
        if stop.asked() {
            return;
        }
        let engine = self
            .engines
            .get(DecisionEngineId::from_code_or_default(engine));
        let provider = engine.id().provider();
        let key = match self.secrets.get(self.owner, provider) {
            Ok(Some(key)) => key,
            // Removed since the job was queued.
            Ok(None) => return,
            Err(error) => {
                tracing::warn!("could not read the key to pick a title: {error}");
                return;
            }
        };
        let titles = post.titles();
        let Some(questions) = title_pick::question(titles) else {
            return;
        };
        let call = title_pick::pick_call(
            provider,
            order.state.chars().count(),
            titles.iter().map(|title| title.chars().count()).sum(),
        );
        let answer = {
            let _paying = match self.costs.paying_for_project(job, &call, post.project) {
                Ok(paying) => paying,
                Err(failure) => {
                    tracing::warn!("no title picked: {}", failure.detail);
                    return;
                }
            };
            engine.decide(&key, &order.state, &questions)
        };
        let decisions = match answer {
            Ok(decisions) => decisions,
            Err(failure) => {
                self.costs
                    .record_failed_for_project(&failure, &call, Some(job), post.project);
                tracing::warn!("no title picked: {}", failure.detail);
                return;
            }
        };
        self.costs.record_for_project(
            PaidCall {
                provider,
                model: &decisions.model,
                purpose: CostPurpose::TitlePick,
                usage: decisions.usage.into(),
                job: Some(job),
                reported: None,
            },
            post.project,
        );
        let Some(title) = title_pick::picked(titles, &decisions) else {
            return;
        };
        if let Err(error) = self.exports.favor_title(post, title) {
            tracing::warn!("could not keep the title picked: {error}");
        }
    }
}

/// Writes export packages, one network after another.
pub(crate) struct ExportHandler {
    pub(crate) owner: ProfileId,
    pub(crate) exports: Arc<dyn ExportRepository>,
    pub(crate) renders: Arc<dyn RenderRepository>,
    pub(crate) files: Arc<dyn ProjectFiles>,
    pub(crate) export_files: Arc<dyn ExportFiles>,
}

impl JobHandler for ExportHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let payload: ExportPayload = parse(payload)?;
        let project: VideoProjectId = id(&payload.project)?;
        let mut checkpoint: ExportCheckpoint = match cx.checkpoint() {
            Some(text) => parse(text)?,
            None => ExportCheckpoint::default(),
        };
        let total = payload.orders.len() as u64;
        for order in &payload.orders {
            if checkpoint.done.contains(&order.network) {
                continue;
            }
            if cx.should_stop() {
                return Ok(());
            }
            let network: Network = order
                .network
                .parse()
                .map_err(|_| JobFailure::unexpected("unknown network"))?;
            let newer = self
                .exports
                .exports(project)
                .map_err(unexpected)?
                .iter()
                .any(|export| {
                    export.network == network
                        && unix_millis(export.exported_at) >= payload.queued_at
                });
            // A newer export of this network stands; retrying an old job
            // does not put back what it replaced.
            if !newer {
                self.export_one(project, &payload.package, network, order)?;
            }
            checkpoint.done.push(order.network.clone());
            let progress = Progress::of(checkpoint.done.len() as u64, total);
            cx.save_checkpoint(to_json(&checkpoint), progress)
                .map_err(unexpected)?;
        }
        Ok(())
    }
}

impl ExportHandler {
    /// Copies one network's render and writes its metadata file.
    fn export_one(
        &self,
        project: VideoProjectId,
        package: &str,
        network: Network,
        order: &ExportOrder,
    ) -> Result<(), JobFailure> {
        let render: RenderId = id(&order.render)?;
        let account: NetworkAccountId = id(&order.account)?;
        let current = self
            .renders
            .renders(project)
            .map_err(unexpected)?
            .iter()
            .any(|saved| saved.account == account && saved.id == render);
        if !current {
            return Err(JobFailure::new(
                JobFailureKind::Media,
                format!("{network}: rendered again since the export was queued; export again"),
            ));
        }
        let file_failure = |error: bardo_domain::ProjectFileError| {
            JobFailure::new(JobFailureKind::Media, format!("{network}: {error}"))
        };
        let mut source = self
            .files
            .open(project, &order.render_file)
            .map_err(file_failure)?;
        self.export_files
            .copy_from(package, network, &order.video_file, &mut source)
            .map_err(file_failure)?;
        self.export_files
            .write(package, network, METADATA_FILE, order.metadata.as_bytes())
            .map_err(file_failure)?;
        match &order.excerpts {
            Some(record) => self
                .export_files
                .write(package, network, EXCERPTS_FILE, record.as_bytes())
                .map_err(file_failure)?,
            // One left from an earlier export tells of another video. Most
            // have none: only a folder there before is looked in.
            None if order.previous.is_some() => {
                if let Err(error) = self.export_files.remove(package, network, EXCERPTS_FILE) {
                    tracing::warn!("could not remove the last export's excerpt record: {error}");
                }
            }
            None => {}
        }
        match &order.thumbnail {
            Some(thumbnail) => {
                let mut picture = self.files.open(project, thumbnail).map_err(file_failure)?;
                self.export_files
                    .copy_from(package, network, THUMBNAIL_FILE, &mut picture)
                    .map_err(file_failure)?;
            }
            // One left from an earlier export would not match the post.
            None => {
                if let Err(error) = self.export_files.remove(package, network, THUMBNAIL_FILE) {
                    tracing::warn!("could not remove the last export's thumbnail: {error}");
                }
            }
        }
        if let Some(previous) = order
            .previous
            .as_ref()
            .filter(|previous| !same_file_name(previous, &order.video_file))
        {
            // A leftover only costs disk space; the export stands.
            if let Err(error) = self.export_files.remove(package, network, previous) {
                tracing::warn!("could not remove the last export's video: {error}");
            }
        }
        let export = Export {
            project,
            owner: self.owner,
            network,
            account,
            package: package.to_owned(),
            video_file: order.video_file.clone(),
            render,
            post: order.post.clone(),
            exported_at: SystemTime::now(),
        };
        self.exports.save_export(&export).map_err(unexpected)?;
        if let Some(review) = &order.ad {
            let review = AdPostReview {
                disclosure: CommercialDisclosure::from_code(&review.disclosure)
                    .unwrap_or(CommercialDisclosure::PaidPartnership),
                sponsors: Vec::new(),
                acknowledged: review.acknowledged.clone(),
            };
            self.exports
                .save_export_ad_review(project, network, &review)
                .map_err(unexpected)?;
        }
        Ok(())
    }
}

impl Bardo {
    pub(crate) fn export_project(&self, id: VideoProjectId) -> Result<VideoProject, ExportError> {
        self.themes
            .project(id)?
            .filter(|project| project.owner == self.profile.id)
            .ok_or(ExportError::ProjectNotFound)
    }

    pub(crate) fn latest_job_of(&self, kind: JobKind, project: VideoProjectId) -> Option<Job> {
        let project = project.to_string();
        self.jobs().into_iter().rev().find(|job| {
            job.kind() == kind
                && serde_json::from_str::<ProjectOf>(job.payload())
                    .is_ok_and(|of| of.project == project)
        })
    }

    /// The facts the metadata template is filled with: the script's, plus
    /// the script itself and the networks to write for.
    pub(crate) fn metadata_values(
        &self,
        project: &VideoProject,
        accounts: &[NetworkAccount],
    ) -> Result<TemplateValues, ExportError> {
        let mut values = self.script_values(project)?;
        let script = self
            .scripts
            .script(project.id)?
            .map(|script| script.text().as_str().to_owned())
            .unwrap_or_else(|| NO_SCRIPT.to_owned());
        let channel_language = self
            .video_details(project)?
            .map(|details| details.language())
            .ok_or(ExportError::ProjectNotFound)?;
        // A highlight dubbed, or read in another language, is posted in it
        // wherever it goes (#718).
        let other = match project.is_highlight() {
            true => self.other_language(project.id)?,
            false => None,
        };
        let english = Catalog::load(UiLanguage::EnUs);
        let networks = accounts
            .iter()
            .map(|account| {
                let language = other
                    .or(account.details.metadata().language())
                    .unwrap_or(channel_language);
                network_line(account, &english.get(Text::ContentLanguageName(language)))
            })
            .collect::<Vec<_>>()
            .join("\n");
        values.insert(TemplateVariable::Script, script);
        values.insert(TemplateVariable::Networks, networks);
        Ok(values)
    }

    /// The template a project's metadata is written from: the ad metadata
    /// template for an ad, the highlight one for a highlight, the metadata
    /// template for every other project.
    pub(crate) fn metadata_template(
        &self,
        project: &VideoProject,
    ) -> Result<TemplateVersion, ExportError> {
        Ok(self.channel_template(
            if project.is_ad() {
                TemplateKind::AdMetadata
            } else if project.is_highlight() {
                TemplateKind::HighlightMetadata
            } else {
                TemplateKind::Metadata
            },
            project.channel,
        )?)
    }

    /// The project's metadata template filled with its facts. An ad's
    /// request carries the rules of every ad after the template's
    /// instructions (and a concept's for a concept), and the claims it may
    /// state whatever the template says; with it, what it read of the
    /// ad's brief.
    fn render_metadata_prompt(
        &self,
        project: &VideoProject,
        accounts: &[NetworkAccount],
        template: &TemplateVersion,
        ad_texts: bool,
    ) -> Result<(RenderedPrompt, Option<ScriptBrief>), ExportError> {
        let mut values = self.metadata_values(project, accounts)?;
        let brief = self.script_brief(project)?;
        if project.is_ad() {
            let script = values.remove(&TemplateVariable::Script).unwrap_or_default();
            let networks = values
                .remove(&TemplateVariable::Networks)
                .unwrap_or_default();
            values = self.ad_script_values(project, brief.as_ref())?;
            values.insert(TemplateVariable::Script, as_data(&script));
            values.insert(TemplateVariable::Networks, as_data(&networks));
        }
        if project.is_highlight() {
            self.insert_highlight_values(project, &mut values)?;
        }
        let mut rendered = template.body.render(&values).map_err(|missing| {
            // Every metadata variable has a value above.
            ExportError::Repository(RepositoryError(Box::new(missing)))
        })?;
        if project.is_highlight() {
            rendered.instructions = with_post_rules(&rendered.instructions);
        }
        if project.is_ad() {
            rendered.instructions = with_ad_rules(&rendered.instructions);
            if brief.as_ref().is_some_and(ScriptBrief::is_concept) {
                rendered.instructions = with_concept_rules(&rendered.instructions);
            }
            if ad_texts {
                rendered.instructions = with_ad_texts_rules(&rendered.instructions);
            }
            let fixed = brief
                .as_ref()
                .map(|brief| brief.fixed_for(&template.body))
                .unwrap_or_default();
            if !fixed.is_empty() {
                rendered.prompt = format!("{}\n\n{fixed}", rendered.prompt);
            }
        }
        Ok((rendered, brief))
    }

    /// The calls writing an ad's metadata makes: the text, then the check
    /// of what it wrote.
    pub(crate) fn metadata_calls(
        rendered: &RenderedPrompt,
        brief: Option<&ScriptBrief>,
    ) -> Vec<PlannedCall> {
        let mut calls = vec![metadata_call(rendered)];
        if brief.is_some() {
            calls.push(check_call_ahead());
        }
        calls
    }

    /// The calls writing the metadata of `project` would make as it is now,
    /// for its accounts, or for every network before a file is rendered.
    pub(crate) fn metadata_calls_ahead(
        &self,
        project: &VideoProject,
    ) -> Result<Vec<PlannedCall>, ExportError> {
        let mut accounts = self.export_accounts(project)?;
        if accounts.is_empty() {
            accounts = self.target_accounts(project)?;
        }
        let order = self.metadata_order(project, &accounts, accounts.len(), true)?;
        Ok(order.calls)
    }

    /// Whether posts of the project need a synthetic-content disclosure:
    /// its narrator's voice is flagged as a clone or a realistic synthetic
    /// voice, and the narration speaks with it, generated or a capture
    /// voiced with it (a recording the user imported, or a capture left in
    /// their own voice, is their own voice); or its cut shows a performed
    /// clip of a look that reads as a real person (#192), or a posed
    /// character whose sheet reads as a photograph (#825); or, for an ad, a
    /// *product in use* scene drawn in a photographic style or one Bardo
    /// cannot tell (#282).
    pub fn needs_disclosure(&self, project: VideoProjectId) -> Result<bool, ExportError> {
        let project = self.export_project(project)?;
        // The people of a highlight speak for themselves; a voice changed
        // into another's is a reason of its own (`synthetic_reasons_of`).
        if project.is_highlight() {
            return Ok(false);
        }
        if self.cut_performs_realistic_look(project.id)?
            || self.cut_shows_photographic_character(project.id)?
            || self.ad_needs_synthetic(&project)?
        {
            return Ok(true);
        }
        let own_voice = self
            .narrations
            .narration(project.id)?
            .is_some_and(|narration| {
                matches!(
                    narration.source,
                    NarrationSource::Imported { .. }
                        | NarrationSource::Captured {
                            voice: CaptureVoice::Own,
                            ..
                        }
                )
            });
        if own_voice {
            return Ok(false);
        }
        Ok(self
            .narrator(&project)?
            .is_some_and(|persona| persona.details.realistic_voice()))
    }

    /// Whether the project's cut, as the editor shows it, shows a performed
    /// clip of a look that reads as a real person: when it was made, or
    /// now (a drawn look marked realistic later still asks for it).
    fn cut_performs_realistic_look(
        &self,
        project: VideoProjectId,
    ) -> Result<bool, RepositoryError> {
        let clips = self.media_assets.performed_clips(project)?;
        if clips.is_empty() {
            return Ok(false);
        }
        // When the look cannot be read, the disclosure errs on the side of
        // being on.
        let realistic_now = self
            .performer_look(project)
            .map_or(true, |look| look.is_some_and(|(_, look)| look.realistic));
        let realistic: Vec<bardo_domain::PerformedClip> = clips
            .into_iter()
            .filter(|clip| clip.realistic || realistic_now)
            .collect();
        if realistic.is_empty() {
            return Ok(false);
        }
        let plan = self.scene_plans.scene_plan(project)?.map(|plan| plan.id);
        let narration = self.narrations.narration(project)?.map(|n| n.id);
        // A cut never saved, or left behind by a new plan or narration,
        // is the rough cut: it plays the performed clips of the narration
        // when the project's rough cut puts them on (#193).
        let saved = self.timelines.saved_timeline(project)?.filter(|saved| {
            plan.is_some()
                && plan == saved.basis.scene_plan()
                && narration == saved.basis.narration()
        });
        let Some(saved) = saved else {
            return Ok(plan.is_some()
                && self.media_assets.performed_in_rough_cut(project)?
                && realistic.iter().any(|clip| {
                    clip.stretch
                        .is_some_and(|stretch| Some(stretch.narration) == narration)
                }));
        };
        let realistic: Vec<bardo_domain::MediaAssetId> =
            realistic.into_iter().map(|clip| clip.asset).collect();
        let files: Vec<String> = self
            .media_assets
            .media_assets(project)?
            .into_iter()
            .filter(|asset| realistic.contains(&asset.id))
            .map(|asset| asset.file)
            .collect();
        Ok(saved.video.iter().any(|item| {
            matches!(&item.picture, bardo_domain::Picture::Footage(file) if files.contains(file))
        }))
    }

    /// Whether the project's cut, as the editor shows it, shows a composed
    /// scene with a posed character of a sheet that reads as a photograph.
    fn cut_shows_photographic_character(
        &self,
        project: VideoProjectId,
    ) -> Result<bool, RepositoryError> {
        let Some(plan) = self.scene_plans.scene_plan(project)? else {
            return Ok(false);
        };
        let mut photographic = Vec::new();
        for (index, scene) in plan.scenes().iter().enumerate() {
            let shows = match crate::shown_pictures::character_of(scene) {
                Some(character) => self
                    .world_book
                    .shown
                    .character_pictures(project, character)?
                    .iter()
                    .any(|shown| shown.picture.is_photographic()),
                None => false,
            };
            if shows {
                photographic.push(index);
            }
        }
        if photographic.is_empty() {
            return Ok(false);
        }
        // A cut never saved, or left behind, is the rough cut: it shows
        // every scene.
        let narration = self.narrations.narration(project)?.map(|n| n.id);
        let saved = self.timelines.saved_timeline(project)?.filter(|saved| {
            saved.basis.scene_plan() == Some(plan.id) && narration == saved.basis.narration()
        });
        Ok(saved.is_none_or(|saved| {
            saved.video.iter().any(|item| {
                matches!(&item.picture, bardo_domain::Picture::Scene(index) if photographic.contains(index))
            })
        }))
    }

    /// What the job that wrote the current metadata cost, priced with
    /// today's rates when it had none: unpriced if any of its calls still
    /// has no rate.
    fn generation_cost(&self, project: VideoProjectId, jobs: &[JobId]) -> Option<Cost> {
        let rates = self.cost_book.rates().ok()?;
        let costs: Vec<Cost> = self
            .cost_book
            .costs
            .project_costs(project)
            .ok()?
            .into_iter()
            .filter(|record| record.job.is_some_and(|job| jobs.contains(&job)))
            .map(|record| record.priced_with(&rates).cost)
            .collect();
        if costs.is_empty() {
            None
        } else if costs.contains(&Cost::Unpriced) {
            Some(Cost::Unpriced)
        } else {
            Some(Cost::Estimated(
                costs.iter().map(|cost| cost.amount()).sum(),
            ))
        }
    }

    /// What `project` exports for (#360): its channel's accounts, and the
    /// networks no account stands behind once a file was rendered for
    /// them, so a network nobody rendered for adds no metadata to write.
    pub(crate) fn export_accounts(
        &self,
        project: &VideoProject,
    ) -> Result<Vec<NetworkAccount>, RepositoryError> {
        let renders = self.renders.renders(project.id)?;
        Ok(self
            .target_accounts(project)?
            .into_iter()
            .filter(|account| {
                !account.is_file_target()
                    || renders.iter().any(|render| render.account == account.id)
            })
            .collect())
    }

    /// The project's Publishing stage.
    pub fn export_view(&self, project: VideoProjectId) -> Result<ExportView, ExportError> {
        let mut view = self.export_stage(project)?;
        let project = self.export_project(project)?;
        view.variety = self.variety_of(&project);
        view.texts_review = self.posts_review(&project)?;
        view.one_estimates = self.one_estimates(&project, &view)?;
        Ok(view)
    }

    /// What writing each network's texts again by itself would cost.
    fn one_estimates(
        &self,
        project: &VideoProject,
        view: &ExportView,
    ) -> Result<Vec<(Network, SpendEstimate)>, ExportError> {
        let written: Vec<Network> = (view.targets.iter())
            .filter(|target| target.metadata.is_some())
            .map(|target| target.network)
            .collect();
        if view.targets.len() < 2 {
            return Ok(Vec::new());
        }
        let accounts = self.export_accounts(project)?;
        (accounts.iter())
            .filter(|account| written.contains(&account.network))
            .map(|account| {
                let only = std::slice::from_ref(account);
                let order = self.metadata_order(project, only, accounts.len(), false)?;
                Ok((account.network, self.estimate(&order.calls)?))
            })
            .collect()
    }

    /// The writing of the texts of `accounts`: its prompt and every call it
    /// makes. `reviewed` networks are what the review that follows it by
    /// itself reads.
    fn metadata_order(
        &self,
        project: &VideoProject,
        accounts: &[NetworkAccount],
        reviewed: usize,
        ad_texts: bool,
    ) -> Result<MetadataOrder, ExportError> {
        let template = self.metadata_template(project)?;
        let (rendered, brief) =
            self.render_metadata_prompt(project, accounts, &template, ad_texts)?;
        let mut calls = Self::metadata_calls(&rendered, brief.as_ref());
        let titles = self.title_order(project, accounts)?;
        calls.extend(self.title_pick_ahead(titles.as_ref(), 0));
        let review = self.posts_review_ahead(project, reviewed, None)?;
        let review_follows = review.is_some();
        calls.extend(review);
        Ok(MetadataOrder {
            template,
            rendered,
            brief,
            titles,
            calls,
            review_follows,
        })
    }

    /// [`Bardo::export_view`] without the variety notice, which reads the
    /// channel's other videos, and the review of the texts: what a list of
    /// videos counts needs neither.
    pub(crate) fn export_stage(&self, project: VideoProjectId) -> Result<ExportView, ExportError> {
        let _writing = self.writing_for(project);
        let project = self.export_project(project)?;
        let accounts = self.export_accounts(&project)?;
        let renders = self.renders.renders(project.id)?;
        let review = self.render_review(project.id);
        let (reuse, synthetic_reasons) = match &review {
            Ok(review) => (review.reuse, review.synthetic_reasons.clone()),
            Err(_) => (None, Vec::new()),
        };
        let current: Vec<NetworkAccountId> = match review {
            Ok(review) => review
                .targets
                .iter()
                .filter(|target| target.last_current)
                .map(|target| target.account)
                .collect(),
            Err(RenderError::NoCut) => Vec::new(),
            Err(error) => return Err(error.into()),
        };
        let metadata = self.posts_as_shown(project.id)?;
        let exports = self.exports.exports(project.id)?;
        let voice_disclosure = self.needs_disclosure(project.id)?;
        let disclosure = voice_disclosure || !synthetic_reasons.is_empty();
        let credits = self.attribution_source(&project)?;
        let ad = self.ad_publishing(&project)?;
        let youtube = accounts
            .iter()
            .any(|account| account.network == Network::YouTube);
        // A long video's YouTube post takes chapters and a thumbnail.
        let (chapters, thumbnail) = if youtube {
            let chapters = match self.chapter_text(project.id) {
                Ok(chapters) => chapters,
                Err(crate::ChaptersError::Repository(error)) => return Err(error.into()),
                Err(_) => None,
            };
            (chapters, self.thumbnail_picture(&project)?)
        } else {
            (None, None)
        };
        let lacks = match youtube {
            true => self.lacks_of(&project, thumbnail.is_some(), chapters.is_some())?,
            false => Vec::new(),
        };
        let render_job = self.latest_job_of(JobKind::Render, project.id);
        let mut posted = self.published_posts(project.id)?;
        let metrics = self.metrics_status(
            &posted
                .iter()
                .map(|post| post.publication.clone())
                .collect::<Vec<_>>(),
        );
        let targets = accounts
            .iter()
            .map(|account| {
                let defaults = account.details.metadata();
                let footer = defaults.description_footer().to_owned();
                let visibility = defaults.visibility();
                let (chapters, thumbnail) = match account.network {
                    Network::YouTube => (chapters.clone(), thumbnail.clone()),
                    _ => (None, None),
                };
                let render = renders
                    .iter()
                    .find(|render| render.account == account.id)
                    .cloned();
                let metadata = metadata
                    .iter()
                    .find(|metadata| metadata.network == account.network)
                    .cloned();
                // What the render shows, credited as the rights are now.
                let shown = render
                    .as_ref()
                    .map(|render| render.credits.files.clone())
                    .unwrap_or_default();
                let attribution = credits.of(&shown);
                let post_credits = credits.credits(&shown);
                let lost_credit = credits.lost_credit(&shown);
                let card = render
                    .as_ref()
                    .and_then(|render| render.credits.card.clone());
                let (conditions, claims) = licences_shown(&attribution);
                let post_footer = |draft: &VideoMetadataDraft| {
                    let placement = if lost_credit {
                        Placement::Missing
                    } else {
                        placement(
                            account.network,
                            Some(draft),
                            &footer,
                            &post_credits,
                            card.as_deref(),
                        )
                    };
                    footer_for(
                        account.network,
                        draft,
                        &footer,
                        &post_credits,
                        &placement,
                        credits.language,
                    )
                };
                let problems = metadata
                    .as_ref()
                    .map(|metadata| {
                        metadata.problems_with(chapters.as_deref(), &post_footer(&metadata.draft()))
                    })
                    .unwrap_or_default();
                let post = metadata.as_ref().map(|metadata| {
                    metadata.post_with(
                        chapters.as_deref(),
                        &post_footer(&metadata.draft()),
                        visibility,
                    )
                });
                let last = exports
                    .iter()
                    .find(|export| export.network == account.network)
                    .cloned();
                let excerpts = (render.as_ref())
                    .and_then(|render| render.excerpts.as_ref())
                    .map(|shown| self.excerpts_notice(project.id, shown))
                    .transpose()?;
                let record = match (&render, &post) {
                    (Some(render), Some(post)) if excerpts.is_some() => {
                        let file = video_file_name(post.title.as_deref().unwrap_or(&project.title));
                        self.record_of(&project, render, &file)?
                    }
                    _ => None,
                };
                let last_current = last.as_ref().is_some_and(|last| {
                    render
                        .as_ref()
                        .is_some_and(|render| render.id == last.render)
                        && post.as_ref().is_some_and(|post| {
                            export_stamp(
                                post,
                                disclosure,
                                thumbnail.as_deref(),
                                ad.as_ref(),
                                record.as_ref(),
                            ) == last.post
                        })
                });
                Ok(ExportTarget {
                    excerpts,
                    account: account.id,
                    network: account.network,
                    handle: account.details.handle().to_owned(),
                    file_only: account.is_file_target(),
                    visibility,
                    footer,
                    chapters,
                    thumbnail,
                    render_current: current.contains(&account.id),
                    file_gone: (render.as_ref())
                        .is_some_and(|render| self.render_file_gone(render, render_job.as_ref())),
                    rendering: (render_job.as_ref())
                        .is_some_and(|job| render_job_writes(job, account.id)),
                    render,
                    metadata,
                    problems,
                    last,
                    last_current,
                    // A file is never posted from Bardo, nor linked (#360):
                    // a post on its network was an account's, since removed.
                    posted: posted
                        .iter()
                        .position(|post| post.publication.network() == account.network)
                        .filter(|_| !account.is_file_target())
                        .map(|at| posted.remove(at)),
                    credits: post_credits,
                    card,
                    language: credits.language,
                    conditions,
                    claims,
                    lost_credit,
                })
            })
            .collect::<Result<Vec<_>, RepositoryError>>()?;
        let order = self.metadata_order(&project, &accounts, accounts.len(), true)?;
        let metadata_job = self.latest_job_of(JobKind::Metadata, project.id);
        let mut wrote: Vec<JobId> = Vec::new();
        for job in (targets.iter()).filter_map(|target| target.metadata.as_ref()?.generation().job)
        {
            if !wrote.contains(&job) {
                wrote.push(job);
            }
        }
        let metadata_cost = self.generation_cost(project.id, &wrote);
        Ok(ExportView {
            project: project.id,
            loose: project.is_loose(),
            disclosure,
            voice_disclosure,
            synthetic_reasons,
            reuse,
            records: self.kept_records(project.id)?,
            variety: None,
            texts_review: None,
            review_follows: order.review_follows,
            writing: metadata_job.as_ref().map_or_else(Vec::new, being_written),
            metadata_job,
            export_job: self.latest_job_of(JobKind::Export, project.id),
            long: self.video_format(&project)? == VideoFormat::Long,
            lacks,
            estimate: self.estimate(&order.calls)?,
            template: order.template,
            one_estimates: Vec::new(),
            metadata_cost,
            package: package_folder(&project.title, project.id),
            targets,
            metrics,
            ad,
        })
    }

    /// What `project`'s YouTube post lacks, given what it has.
    fn lacks_of(
        &self,
        project: &VideoProject,
        thumbnail: bool,
        chapters: bool,
    ) -> Result<Vec<PostLack>, RepositoryError> {
        let mut lacks = Vec::new();
        if self.video_format(project)? != VideoFormat::Long {
            return Ok(lacks);
        }
        if !thumbnail {
            lacks.push(PostLack::Thumbnail);
        }
        if !chapters && self.wants_chapters(project)? {
            lacks.push(PostLack::Chapters);
        }
        Ok(lacks)
    }

    /// What `project`'s YouTube post lacks (#856); nothing where no YouTube
    /// post is made of it.
    pub(crate) fn post_lacks(
        &self,
        project: &VideoProject,
    ) -> Result<Vec<PostLack>, RepositoryError> {
        let accounts = self.export_accounts(project)?;
        if !(accounts.iter()).any(|account| account.network == Network::YouTube) {
            return Ok(Vec::new());
        }
        let chapters = match self.chapter_text(project.id) {
            Ok(chapters) => chapters.is_some(),
            Err(crate::ChaptersError::Repository(error)) => return Err(error),
            Err(_) => false,
        };
        self.lacks_of(
            project,
            self.thumbnail_picture(project)?.is_some(),
            chapters,
        )
    }

    /// Where the project's exports stand: how many networks have a render,
    /// how many are exported as they are now, and the latest export job.
    pub fn export_summary(&self, project: VideoProjectId) -> Result<ExportSummary, ExportError> {
        Ok(self.export_stage(project)?.summary())
    }

    /// Starts a job in which Claude writes every network's title,
    /// description and tags from the current metadata template. The new
    /// metadata replaces the current one, edits included. Past Claude's
    /// budget it needs `consent`.
    pub fn generate_metadata(
        &self,
        project: VideoProjectId,
        consent: BudgetConsent,
    ) -> Result<JobId, ExportError> {
        self.write_metadata(project, None, consent)
    }

    /// [`Bardo::generate_metadata`] for `network` alone: the other
    /// networks' texts, and an ad's texts for ad managers, stay as they are.
    pub fn rewrite_metadata(
        &self,
        project: VideoProjectId,
        network: Network,
        consent: BudgetConsent,
    ) -> Result<JobId, ExportError> {
        self.write_metadata(project, Some(network), consent)
    }

    fn write_metadata(
        &self,
        project: VideoProjectId,
        only: Option<Network>,
        consent: BudgetConsent,
    ) -> Result<JobId, ExportError> {
        let _writing = self.writing_for(project);
        let project = self.export_project(project)?;
        if self.work_busy(&Work::Metadata(project.id.to_string())) {
            return Err(ExportError::Busy);
        }
        let mut accounts = self.export_accounts(&project)?;
        let reviewed = accounts.len();
        accounts.retain(|account| only.is_none_or(|only| account.network == only));
        if accounts.is_empty() {
            return Err(ExportError::NoAccounts);
        }
        // The video's own project pays, whichever project is open.
        let payer = project
            .channel
            .and_then(|channel| self.project_of_channel(channel));
        if self.key_state_for(payer, Provider::Claude) == KeyState::NotSet {
            return Err(ExportError::MissingKey(Provider::Claude));
        }
        let MetadataOrder {
            template,
            rendered,
            brief,
            titles,
            calls,
            ..
        } = self.metadata_order(&project, &accounts, reviewed, only.is_none())?;
        self.checks_ready(payer, &calls)?;
        if let Err(estimate) = self.check_video_budget(project.id, &calls, consent)? {
            return Err(ExportError::OverBudget(estimate));
        }
        let payload = MetadataPayload {
            project: project.id.to_string(),
            template: template.id.to_string(),
            template_number: template.number,
            instructions: rendered.instructions,
            prompt: rendered.prompt,
            networks: accounts
                .iter()
                .map(|account| account.network.code().to_owned())
                .collect(),
            check: brief.as_ref().map(CheckBrief::of),
            brief_at: brief.as_ref().map_or(0, |brief| {
                crate::claims_check::millis(brief.brief.changed_at())
            }),
            ad_texts: only.is_none() && project.is_ad(),
            titles,
        };
        let job = Job::new(self.profile.id, JobKind::Metadata, to_json(&payload));
        // The review that follows it by itself, where its switch is on.
        self.note_due_review(
            &project,
            bardo_domain::ReviewKind::PostTexts,
            job.id(),
            consent,
        )?;
        Ok(self.jobs.enqueue(job)?)
    }

    /// Replaces a network's metadata with the user's. Text over the
    /// network's limits is kept, flagged, and keeps that network out of an
    /// export until it fits.
    pub fn edit_metadata(
        &self,
        project: VideoProjectId,
        network: Network,
        draft: VideoMetadataDraft,
    ) -> Result<VideoMetadata, ExportError> {
        let project = self.export_project(project)?;
        let mut metadata = self
            .exports
            .video_metadata(project.id)?
            .into_iter()
            .find(|metadata| metadata.network == network)
            .ok_or(ExportError::NoMetadata)?;
        let touches = self.highlight_touches(project.id)?;
        let shown = metadata.clone().masked(&touches);
        if metadata.edit(metadata.unmasked(&shown, draft), SystemTime::now()) {
            self.saw_made(
                UnseenKind::PostText(network),
                metadata.generation(),
                SeenHow::Edited,
            )?;
            self.exports
                .save_video_metadata(std::slice::from_ref(&metadata))?;
        }
        Ok(metadata.masked(&touches))
    }

    /// Queues the export of the chosen networks of `view`'s project, each
    /// with its render and post as stored now (not as `view` last read
    /// them). Refuses a network that cannot be exported, and refuses while
    /// the project is rendering.
    pub fn start_export(
        &self,
        view: &ExportView,
        chosen: &[Network],
    ) -> Result<JobId, ExportError> {
        self.start_ad_export(view, chosen, &[])
    }

    /// [`Bardo::start_export`] for an ad, with the keys of the review's
    /// items the user `acknowledged` (#282): an ad with any left out does
    /// not start. They are kept with each network's export, and its
    /// metadata file carries the commercial disclosure reminder and the
    /// lists.
    pub fn start_ad_export(
        &self,
        view: &ExportView,
        chosen: &[Network],
        acknowledged: &[String],
    ) -> Result<JobId, ExportError> {
        let project = self.export_project(view.project)?;
        if self
            .latest_job_of(JobKind::Export, project.id)
            .is_some_and(|job| job.state().is_active())
        {
            return Err(ExportError::AlreadyExporting);
        }
        if self
            .latest_job_of(JobKind::Render, project.id)
            .is_some_and(|job| job.state().is_active())
        {
            return Err(ExportError::Rendering);
        }
        // What is stored now, not what the screen last read.
        let now = self.export_view(project.id)?;
        let targets: Vec<&ExportTarget> = now
            .targets
            .iter()
            .filter(|target| chosen.contains(&target.network))
            .collect();
        if targets.is_empty() {
            return Err(ExportError::NothingChosen);
        }
        if (targets.iter()).any(|target| target.block() == Some(ExportBlock::FileGone)) {
            return Err(ExportError::FileGone);
        }
        if targets.iter().any(|target| !target.can_export()) {
            return Err(ExportError::Blocked);
        }
        let ad = now.ad.as_ref();
        if let Some(ad) = ad
            && !unacknowledged(&ad.items, acknowledged).is_empty()
        {
            return Err(ExportError::NotAcknowledged);
        }
        let review = ad.map(|ad| OrderReview {
            disclosure: ad.disclosure.code().to_owned(),
            acknowledged: ad.keys(),
        });
        let orders = targets
            .iter()
            .map(|target| {
                let render = target.render.as_ref().ok_or(ExportError::Blocked)?;
                let post = target.post().ok_or(ExportError::Blocked)?;
                let video_file = video_file_name(post.title.as_deref().unwrap_or(&project.title));
                let record = self.record_of(&project, render, &video_file)?;
                Ok(ExportOrder {
                    network: target.network.code().to_owned(),
                    account: target.account.to_string(),
                    render: render.id.to_string(),
                    render_file: render.file.clone(),
                    metadata: self.metadata_file(
                        target,
                        &post,
                        render,
                        &video_file,
                        now.disclosure,
                        ad,
                    ),
                    post: export_stamp(
                        &post,
                        now.disclosure,
                        target.thumbnail.as_deref(),
                        ad,
                        record.as_ref(),
                    ),
                    thumbnail: target.thumbnail.clone(),
                    excerpts: record.map(|record| record.text),
                    ad: review.clone(),
                    previous: target
                        .last
                        .as_ref()
                        .filter(|last| last.package == now.package)
                        .map(|last| last.video_file.clone()),
                    video_file,
                })
            })
            .collect::<Result<Vec<_>, ExportError>>()?;
        let payload = ExportPayload {
            project: project.id.to_string(),
            package: now.package.clone(),
            queued_at: unix_millis(SystemTime::now()),
            orders,
        };
        let out = targets
            .iter()
            .find_map(|target| target.render.as_ref()?.graphics);
        let shows: Vec<bardo_domain::ShownLink> = targets
            .iter()
            .filter_map(|target| target.render.as_ref())
            .flat_map(|render| render.shows.iter().copied())
            .collect();
        let job = Job::new(self.profile.id, JobKind::Export, to_json(&payload));
        let id = self.jobs.enqueue(job)?;
        self.keep_graphics(project.id, out, &shows);
        Ok(id)
    }

    /// The project's latest export job.
    pub fn export_job(&self, project: VideoProjectId) -> Option<Job> {
        self.latest_job_of(JobKind::Export, project)
    }

    /// The project's latest metadata job.
    pub fn metadata_job(&self, project: VideoProjectId) -> Option<Job> {
        self.latest_job_of(JobKind::Metadata, project)
    }

    /// Where a network's export folder is on disk.
    pub fn export_folder(&self, export: &Export) -> PathBuf {
        self.export_files.folder(&export.package, export.network)
    }

    /// The record of the excerpts `render` shows, for the file its export
    /// is named (#479); `None` for one that shows none.
    fn record_of(
        &self,
        project: &VideoProject,
        render: &Render,
        video_file: &str,
    ) -> Result<Option<Record>, RepositoryError> {
        (render.excerpts.as_ref())
            .map(|shown| {
                self.excerpts_record(project, render.network, video_file, render.duration, shown)
            })
            .transpose()
    }

    /// The metadata file of one network's export, in the interface
    /// language: what to paste in each field of the upload form, the
    /// visibility to pick, and the disclosure to apply when it is needed.
    fn metadata_file(
        &self,
        target: &ExportTarget,
        post: &Post,
        render: &Render,
        video_file: &str,
        disclosure: bool,
        ad: Option<&AdPublishing>,
    ) -> String {
        let (width, height) = render.preset.dimensions();
        let mut blocks = vec![
            if target.handle.is_empty() {
                // A loose video's file: no account stands behind it.
                self.text(Text::NetworkName(target.network)).into_owned()
            } else {
                format!(
                    "{} · @{}",
                    self.text(Text::NetworkName(target.network)),
                    target.handle
                )
            },
            self.text_with(
                Text::ExportFileVideo,
                &[
                    ("file", video_file),
                    ("size", &format!("{width}×{height}")),
                    ("aspect", render.preset.aspect.code()),
                    ("length", &clock(render.duration)),
                ],
            ),
        ];
        let field = |label: Text, value: &str| format!("{}\n{value}", self.text(label));
        if let Some(title) = &post.title {
            blocks.push(field(Text::ExportFileTitle, title));
        }
        if let Some(text) = &post.text {
            let label = if post.title.is_some() {
                Text::ExportFileDescription
            } else {
                Text::ExportFileCaption
            };
            blocks.push(field(label, text));
        }
        if !post.tags.is_empty() {
            blocks.push(field(Text::ExportFileTags, &post.tags.join(", ")));
        }
        if target.thumbnail.is_some() {
            blocks.push(self.text_with(Text::ExportFileThumbnail, &[("file", THUMBNAIL_FILE)]));
        }
        blocks.push(self.text_with(
            Text::ExportFileVisibility,
            &[(
                "visibility",
                &self.text(Text::VisibilityName(post.visibility)),
            )],
        ));
        if disclosure {
            blocks.push(self.disclosure_text(target.network));
        }
        // The whole attribution block, always (#442), and where it went.
        if !target.credits.is_empty() {
            let placement = self.text(match target.placement() {
                Placement::Card => Text::AttributionFileOnCard,
                Placement::OnScreen => Text::AttributionFileOnScreen,
                _ => Text::AttributionFileInText,
            });
            blocks.push(format!(
                "{}\n{placement}\n{}",
                self.text(Text::AttributionFileHeading),
                target.credits.shown()
            ));
        }
        if let Some(ad) = ad {
            if ad.disclosure != CommercialDisclosure::None {
                blocks.push(self.commercial_reminder(target.network, ad.disclosure));
            }
            if !ad.items.is_empty() {
                let lines: Vec<String> = ad
                    .items
                    .iter()
                    .map(|item| format!("- {}", self.ad_item_text(item)))
                    .collect();
                blocks.push(format!(
                    "{}\n{}",
                    self.text(Text::AdItemsHeading),
                    lines.join("\n")
                ));
            }
        }
        let mut text = blocks.join("\n\n");
        text.push('\n');
        // Notepad and every upload form take Windows line ends.
        text.replace('\n', "\r\n")
    }

    /// The disclosure reminder for one network, as one sentence.
    pub fn disclosure_text(&self, network: Network) -> String {
        format!(
            "{} {}",
            self.text(Text::DisclosureReminder),
            self.text(Text::DisclosureHow(network))
        )
    }

    /// A metadata problem as one sentence, with the network's limit.
    pub fn metadata_problem_text(&self, problem: MetadataProblem, network: Network) -> String {
        let rules = network.metadata_rules();
        let limit = match problem {
            MetadataProblem::TitleTooLong => rules.title,
            MetadataProblem::TextTooLong => rules.text,
            MetadataProblem::TooManyTags => rules.max_tags,
            MetadataProblem::TagsTooLong => rules.max_tag_chars,
            _ => None,
        };
        self.text_with(
            Text::MetadataProblem(problem),
            &[("limit", &limit.map(|n| n.to_string()).unwrap_or_default())],
        )
    }

    /// The live counters of a draft for `network`: what breaks its rules
    /// with the account's footer, before saving.
    pub fn metadata_draft_problems(
        &self,
        network: Network,
        draft: &VideoMetadataDraft,
        chapters: Option<&str>,
        footer: &str,
    ) -> Vec<MetadataProblem> {
        let chapters = bardo_domain::fitting_chapters(network, draft, chapters, footer);
        problems_with(network, draft, chapters, footer)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use bardo_domain::{
        CostRepository, JobState, Meter, Money, NetworkAccountDraft, PersonaDetails, PersonaDraft,
        PersonaRepository, TokenUsage,
    };
    use std::sync::atomic::{AtomicBool, Ordering};

    use bardo_domain::ProjectFileError;
    use bardo_storage::MemoryExportFiles;

    use super::*;
    use crate::render::tests::{checked, render_all};
    use crate::scenes::tests::{Harness, done, wait_done};

    /// Export files in memory whose copies wait while `hold` is set, so a
    /// test can catch an export job running.
    #[derive(Default)]
    struct HeldExports {
        inner: Arc<MemoryExportFiles>,
        hold: AtomicBool,
        /// Copying a video fails.
        fail: AtomicBool,
    }

    impl ExportFiles for HeldExports {
        fn write(
            &self,
            package: &str,
            network: Network,
            name: &str,
            bytes: &[u8],
        ) -> Result<(), ProjectFileError> {
            self.inner.write(package, network, name, bytes)
        }

        fn copy_from(
            &self,
            package: &str,
            network: Network,
            name: &str,
            source: &mut dyn std::io::Read,
        ) -> Result<(), ProjectFileError> {
            while self.hold.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(2));
            }
            if self.fail.load(Ordering::SeqCst) {
                return Err(ProjectFileError {
                    name: name.to_owned(),
                    source: std::io::Error::other("the disk is full"),
                });
            }
            self.inner.copy_from(package, network, name, source)
        }

        fn remove(
            &self,
            package: &str,
            network: Network,
            name: &str,
        ) -> Result<(), ProjectFileError> {
            self.inner.remove(package, network, name)
        }

        fn exists(&self, package: &str, network: Network, name: &str) -> bool {
            self.inner.exists(package, network, name)
        }

        fn folder(&self, package: &str, network: Network) -> PathBuf {
            self.inner.folder(package, network)
        }

        fn copy_ad_from(
            &self,
            package: &str,
            shape: bardo_domain::FrameShape,
            name: &str,
            source: &mut dyn std::io::Read,
        ) -> Result<(), ProjectFileError> {
            self.inner.copy_ad_from(package, shape, name, source)
        }

        fn write_ad(
            &self,
            package: &str,
            shape: bardo_domain::FrameShape,
            name: &str,
            bytes: &[u8],
        ) -> Result<(), ProjectFileError> {
            self.inner.write_ad(package, shape, name, bytes)
        }

        fn remove_ad(
            &self,
            package: &str,
            shape: bardo_domain::FrameShape,
            name: &str,
        ) -> Result<(), ProjectFileError> {
            self.inner.remove_ad(package, shape, name)
        }

        fn ad_folder(&self, package: &str, shape: bardo_domain::FrameShape) -> PathBuf {
            self.inner.ad_folder(package, shape)
        }
    }

    const CLAUDE_KEY: &str = "sk-ant-api03-test-key-0001";

    pub(crate) fn add_account(
        app: &Bardo,
        project: &VideoProject,
        network: Network,
        draft: NetworkAccountDraft,
    ) {
        app.add_network_account(
            project.channel.unwrap(),
            network,
            NetworkAccountDraft {
                handle: "archives".into(),
                ..draft
            },
        )
        .unwrap();
    }

    fn answer(posts: serde_json::Value) -> String {
        serde_json::json!({ "posts": posts }).to_string()
    }

    pub(crate) fn youtube_and_tiktok() -> String {
        answer(serde_json::json!([
            {
                "network": "youtube",
                "title": "The probe nobody found",
                "description": "In 1969 a probe went silent.",
                "tags": ["space history", "nasa"]
            },
            {
                "network": "tiktok",
                "title": "",
                "description": "The probe nobody found.",
                "tags": ["#space", "nasa"]
            }
        ]))
    }

    /// A post of every network, each within its rules.
    pub(crate) fn for_every_network() -> String {
        answer(
            Network::ALL
                .iter()
                .map(|network| {
                    serde_json::json!({
                        "network": network.code(),
                        "title": match network {
                            Network::YouTube | Network::Kick => "The probe nobody found",
                            _ => "",
                        },
                        "description": "In 1969 a probe went silent.",
                        "tags": ["space"]
                    })
                })
                .collect(),
        )
    }

    pub(crate) struct Setup {
        pub(crate) h: Harness,
        pub(crate) app: Bardo,
        pub(crate) exports: Arc<MemoryExportFiles>,
        held: Arc<HeldExports>,
        pub(crate) project: VideoProject,
    }

    impl Setup {
        /// Has every export wait where it copies its video, or go on.
        pub(crate) fn hold_exports(&self, hold: bool) {
            self.held.hold.store(hold, Ordering::SeqCst);
        }

        /// Bardo closes, leaving its data and fakes.
        pub(crate) fn close(self) -> (Harness, VideoProject) {
            let Setup {
                h, app, project, ..
            } = self;
            drop(app);
            (h, project)
        }

        /// Bardo closes, then opens again on `db`: the data a restore put
        /// in place (`bardo_storage::apply_pending_restore`).
        pub(crate) fn reopen_on(mut self, db: Arc<bardo_storage::Database>) -> Setup {
            drop(self.app);
            self.h.db = db;
            self.app = self.h.start_with_exports(Arc::clone(&self.held) as _);
            self
        }

        /// Bardo closes, then opens again on the same data.
        pub(crate) fn restart(self) -> Setup {
            let Setup {
                h,
                app,
                exports,
                held,
                project,
            } = self;
            drop(app);
            let app = h.start_with_exports(Arc::clone(&held) as _);
            Setup {
                h,
                app,
                exports,
                held,
                project,
            }
        }
    }

    /// A drawn project with YouTube and TikTok accounts, rendered for both.
    pub(crate) fn rendered() -> Setup {
        rendered_with(&[])
    }

    /// `rendered`, with accounts on `more` networks too.
    pub(crate) fn rendered_with(more: &[Network]) -> Setup {
        let s = unrendered_with(more);
        render_all(&s.app, s.project.id);
        s
    }

    /// `rendered_with`, before anything is rendered.
    pub(crate) fn unrendered_with(more: &[Network]) -> Setup {
        unrendered_in(Harness::new(), more)
    }

    /// `unrendered_with`, on harness `h`.
    pub(crate) fn unrendered_in(h: Harness, more: &[Network]) -> Setup {
        let held: Arc<HeldExports> = Arc::default();
        let exports = Arc::clone(&held.inner);
        let mut app = h.start_with_exports(Arc::clone(&held) as _);
        app.save_provider_key(Provider::Claude, CLAUDE_KEY).unwrap();
        let (project, _) = h.drawn_project(&app);
        add_account(
            &app,
            &project,
            Network::YouTube,
            NetworkAccountDraft {
                tags: vec!["space".into()],
                description_footer: "Sources in the channel.".into(),
                ..NetworkAccountDraft::default()
            },
        );
        add_account(
            &app,
            &project,
            Network::TikTok,
            NetworkAccountDraft::default(),
        );
        for network in more {
            add_account(&app, &project, *network, NetworkAccountDraft::default());
        }
        Setup {
            h,
            app,
            exports,
            held,
            project,
        }
    }

    pub(crate) fn generated(s: &Setup) -> ExportView {
        s.h.text.answers.lock().unwrap().push(youtube_and_tiktok());
        *s.h.text.usage.lock().unwrap() = TokenUsage {
            input_tokens: 2_000,
            output_tokens: 600,
            cached_input_tokens: 0,
        };
        done(
            &s.app,
            s.app
                .generate_metadata(s.project.id, BudgetConsent::Ask)
                .unwrap(),
        );
        s.app.export_view(s.project.id).unwrap()
    }

    pub(crate) fn target(view: &ExportView, network: Network) -> &ExportTarget {
        view.targets
            .iter()
            .find(|target| target.network == network)
            .unwrap()
    }

    #[test]
    fn metadata_whose_answer_is_lost_is_asked_for_once_and_is_in_costs() {
        use crate::costs::tests::{lost_answer, only_cost};

        let s = rendered();
        let before = s.h.text.requests().len();
        *s.h.text.failure.lock().unwrap() = Some(lost_answer());
        let id = s
            .app
            .generate_metadata(s.project.id, BudgetConsent::Ask)
            .unwrap();
        let job = wait_done(&s.app, id);
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(job.attempts(), 1, "not made again by the queue");
        assert_eq!(job.failure().unwrap().kind, JobFailureKind::AnswerLost);
        assert_eq!(s.h.text.requests().len() - before, 1);
        assert_eq!(s.h.text.unstoppable(), 0, "the job hands over its stop");
        let cost = only_cost(&*s.h.db, s.app.profile().id, CostPurpose::Metadata);
        assert_eq!((cost.project, cost.job), (Some(s.project.id), Some(id)));
    }

    #[test]
    fn a_long_videos_youtube_export_carries_its_saved_thumbnail() {
        let s = rendered();
        generated(&s);
        let view = s.app.export_view(s.project.id).unwrap();
        assert_eq!(target(&view, Network::YouTube).thumbnail, None);
        let file = crate::thumbnails::tests::saved_thumbnail(&s.app, s.project.id);
        let view = s.app.export_view(s.project.id).unwrap();
        assert_eq!(target(&view, Network::YouTube).thumbnail, Some(file));
        assert_eq!(target(&view, Network::TikTok).thumbnail, None);
        done(
            &s.app,
            s.app
                .start_export(&view, &[Network::YouTube, Network::TikTok])
                .unwrap(),
        );
        let package = &view.package;
        assert_eq!(
            s.exports
                .read(package, Network::YouTube, THUMBNAIL_FILE)
                .unwrap(),
            b"jpeg"
        );
        assert!(!s.exports.exists(package, Network::TikTok, THUMBNAIL_FILE));
        let text = String::from_utf8(
            s.exports
                .read(package, Network::YouTube, METADATA_FILE)
                .unwrap(),
        )
        .unwrap();
        assert!(
            text.contains("Thumbnail: thumbnail.jpg (1280×720)"),
            "{text}"
        );
        let view = s.app.export_view(s.project.id).unwrap();
        assert!(view.targets.iter().all(|t| t.last_current));

        // A thumbnail changed since makes the export outdated.
        let thumbnail = s.app.thumbnail(s.project.id).unwrap().thumbnail;
        let mut edit = crate::ThumbnailEdit::of(&thumbnail);
        edit.text = "Found".into();
        s.app.edit_thumbnail(s.project.id, edit).unwrap();
        let view = s.app.export_view(s.project.id).unwrap();
        let youtube = target(&view, Network::YouTube);
        assert_eq!(youtube.thumbnail, None);
        assert!(!youtube.last_current);
        assert!(target(&view, Network::TikTok).last_current);
        done(
            &s.app,
            s.app.start_export(&view, &[Network::YouTube]).unwrap(),
        );
        assert!(!s.exports.exists(package, Network::YouTube, THUMBNAIL_FILE));
    }

    #[test]
    fn a_long_videos_youtube_post_says_what_it_lacks() {
        let s = rendered();
        let view = generated(&s);
        let both = [PostLack::Thumbnail, PostLack::Chapters];
        assert_eq!(view.lacks, both);
        assert_eq!(view.lacks_to_say(), both);
        // It holds nothing back.
        assert!(view.exportable().contains(&Network::YouTube));
        assert_eq!(s.app.post_lacks(&s.project).unwrap(), both);
        let lacks = |network| s.app.upload_review(s.project.id, network).unwrap().lacks;
        assert_eq!(lacks(Network::YouTube), both);
        assert!(lacks(Network::TikTok).is_empty());

        crate::thumbnails::tests::saved_thumbnail(&s.app, s.project.id);
        let view = s.app.export_view(s.project.id).unwrap();
        assert_eq!(view.lacks, [PostLack::Chapters]);

        // A Short's post takes neither.
        let short = s
            .app
            .set_project_format(s.project.id, Some(VideoFormat::Short))
            .unwrap();
        assert!(s.app.export_view(short.id).unwrap().lacks.is_empty());
        assert!(s.app.post_lacks(&short).unwrap().is_empty());
        assert!(lacks(Network::YouTube).is_empty());
    }

    #[test]
    fn claude_writes_each_networks_metadata_from_the_script_and_the_accounts() {
        let s = rendered();
        let before = s.app.export_view(s.project.id).unwrap();
        assert_eq!(before.targets.len(), 2);
        assert!(
            before
                .targets
                .iter()
                .all(|t| t.block() == Some(ExportBlock::NoMetadata))
        );
        assert!(before.exportable().is_empty());

        let view = generated(&s);
        let request = s.h.text.requests().pop().unwrap();
        assert!(matches!(request.format, TextFormat::Json { .. }));
        assert!(
            request
                .prompt
                .contains("- youtube (@archives): title up to 100 characters")
        );
        assert!(request.prompt.contains("account's default tags: space"));
        assert!(
            request
                .prompt
                .contains("the account adds a footer of 23 characters")
        );
        assert!(request.prompt.contains("- tiktok (@archives): no title"));
        assert!(request.prompt.contains("written in Portuguese"));
        let script = s.app.script(s.project.id).unwrap().script.unwrap();
        assert!(request.prompt.contains(script.text().as_str()));

        let youtube = target(&view, Network::YouTube);
        let metadata = youtube.metadata.as_ref().unwrap();
        assert_eq!(metadata.title(), "The probe nobody found");
        assert_eq!(metadata.tags(), ["space history", "nasa"]);
        assert!(youtube.problems.is_empty());
        let post = youtube.post().unwrap();
        assert_eq!(
            post.text.as_deref(),
            Some("In 1969 a probe went silent.\n\nSources in the channel.")
        );
        let tiktok = target(&view, Network::TikTok);
        assert_eq!(tiktok.metadata.as_ref().unwrap().tags(), ["space", "nasa"]);
        assert_eq!(
            tiktok.post().unwrap().text.as_deref(),
            Some("The probe nobody found.\n\n#space #nasa")
        );
        assert_eq!(view.exportable(), [Network::YouTube, Network::TikTok]);

        // Provenance and cost.
        let generation = view.generation().unwrap();
        assert_eq!(generation.model, "claude-fake");
        assert_eq!(generation.template.number, 1);
        assert_eq!(generation.usage.input_tokens, 2_000);
        assert_eq!(view.metadata_cost, Some(Cost::Unpriced));
        let records = s.h.db.project_costs(s.project.id).unwrap();
        let record = records
            .iter()
            .find(|record| record.purpose == CostPurpose::Metadata)
            .unwrap();
        assert_eq!(record.usage.input_tokens, 2_000);
        // A rate added later prices it: $4 and $20 per million tokens.
        s.app
            .save_rate(Provider::Claude, "claude-fake", Meter::InputTokens, "4")
            .unwrap();
        s.app
            .save_rate(Provider::Claude, "claude-fake", Meter::OutputTokens, "20")
            .unwrap();
        assert_eq!(
            s.app.export_view(s.project.id).unwrap().metadata_cost,
            Some(Cost::Estimated(Money::from_micros(8_000 + 12_000)))
        );
    }

    #[test]
    fn one_networks_texts_are_written_again_and_the_others_stay() {
        let s = rendered();
        s.app
            .save_rate(Provider::Claude, "claude-fake", Meter::InputTokens, "4")
            .unwrap();
        s.app
            .save_rate(Provider::Claude, "claude-fake", Meter::OutputTokens, "20")
            .unwrap();
        let view = generated(&s);
        let priced: Vec<Network> = view.one_estimates.iter().map(|(of, _)| *of).collect();
        assert_eq!(priced, [Network::YouTube, Network::TikTok]);
        let once = view.metadata_cost.unwrap().amount();
        let mine = VideoMetadataDraft {
            title: "My own title".into(),
            description: "Mine.".into(),
            tags: vec!["moon".into()],
        };
        s.app
            .edit_metadata(s.project.id, Network::YouTube, mine.clone())
            .unwrap();

        // The answer brings both posts; only the one asked for is kept.
        s.h.text.answers.lock().unwrap().push(youtube_and_tiktok());
        let job = s
            .app
            .rewrite_metadata(s.project.id, Network::TikTok, BudgetConsent::Ask)
            .unwrap();
        done(&s.app, job);
        // Only that one is shown as being written, and only while it is.
        let view = s.app.export_view(s.project.id).unwrap();
        assert!(view.writing.is_empty());
        let ran = view.metadata_job.unwrap();
        let queued = Job::new(ran.owner(), JobKind::Metadata, ran.payload());
        assert_eq!(being_written(&queued), [Network::TikTok]);
        let request = s.h.text.requests().pop().unwrap();
        assert!(request.prompt.contains("- tiktok (@archives)"));
        assert!(!request.prompt.contains("- youtube (@archives)"));

        let view = s.app.export_view(s.project.id).unwrap();
        let of = |network| target(&view, network).metadata.as_ref().unwrap();
        assert_eq!(of(Network::YouTube).draft(), mine);
        assert!(of(Network::YouTube).is_edited());
        assert_eq!(of(Network::TikTok).generation().job, Some(job));
        // What the texts on show cost is both writings.
        assert_eq!(
            view.metadata_cost.unwrap().amount().micros(),
            once.micros() * 2
        );

        assert!(matches!(
            s.app
                .rewrite_metadata(s.project.id, Network::X, BudgetConsent::Ask),
            Err(ExportError::NoAccounts)
        ));
    }

    #[test]
    fn edits_over_a_limit_are_kept_flagged_and_block_the_export() {
        let s = rendered();
        generated(&s);
        let long = VideoMetadataDraft {
            title: "t".repeat(101),
            description: "Edited.".into(),
            tags: vec!["moon".into()],
        };
        let edited = s
            .app
            .edit_metadata(s.project.id, Network::YouTube, long)
            .unwrap();
        assert!(edited.is_edited());
        let view = s.app.export_view(s.project.id).unwrap();
        let youtube = target(&view, Network::YouTube);
        assert_eq!(youtube.problems, [MetadataProblem::TitleTooLong]);
        assert_eq!(youtube.block(), Some(ExportBlock::Problems));
        assert_eq!(view.exportable(), [Network::TikTok]);
        assert!(matches!(
            s.app.start_export(&view, &[Network::YouTube]),
            Err(ExportError::Blocked)
        ));
        assert!(
            s.app
                .metadata_problem_text(MetadataProblem::TitleTooLong, Network::YouTube)
                .contains("100")
        );
        assert!(matches!(
            s.app
                .edit_metadata(s.project.id, Network::X, VideoMetadataDraft::default()),
            Err(ExportError::NoMetadata)
        ));
    }

    #[test]
    fn exporting_writes_a_folder_per_network_with_the_video_and_metadata() {
        let s = rendered();
        let view = generated(&s);
        assert!(matches!(
            s.app.start_export(&view, &[]),
            Err(ExportError::NothingChosen)
        ));
        let job = done(
            &s.app,
            s.app
                .start_export(&view, &[Network::YouTube, Network::TikTok])
                .unwrap(),
        );
        assert_eq!(export_job_networks(&job), (2, 2));

        let package = &view.package;
        assert!(package.starts_with(&s.project.title.chars().take(8).collect::<String>()));
        assert_eq!(
            s.exports.names(package, Network::YouTube),
            ["The probe nobody found.mp4", "metadata.txt"]
        );
        let rendered = s.h.files.read(s.project.id, "render-youtube.mp4").unwrap();
        assert_eq!(
            s.exports
                .read(package, Network::YouTube, "The probe nobody found.mp4")
                .unwrap(),
            rendered
        );
        // TikTok has no title: the video is named after the project.
        let tiktok_video = video_file_name(&s.project.title);
        assert_eq!(
            s.exports.names(package, Network::TikTok),
            [tiktok_video.as_str(), "metadata.txt"]
        );

        let text = String::from_utf8(
            s.exports
                .read(package, Network::YouTube, METADATA_FILE)
                .unwrap(),
        )
        .unwrap();
        assert!(text.contains("YouTube · @archives\r\n"), "{text}");
        assert!(text.contains("\r\nThe probe nobody found\r\n"), "{text}");
        assert!(
            text.contains("In 1969 a probe went silent.\r\n\r\nSources in the channel."),
            "{text}"
        );
        assert!(text.contains("space history, nasa"), "{text}");
        // The channel makes long videos, so YouTube's file is 16:9.
        assert!(text.contains("1920×1080, 16:9"), "{text}");
        assert!(!text.contains('\u{26a0}') && !text.to_lowercase().contains("synthetic"));
        let caption = String::from_utf8(
            s.exports
                .read(package, Network::TikTok, METADATA_FILE)
                .unwrap(),
        )
        .unwrap();
        assert!(caption.contains("#space #nasa"), "{caption}");

        let view = s.app.export_view(s.project.id).unwrap();
        assert!(view.targets.iter().all(|t| t.last_current));
        let summary = s.app.export_summary(s.project.id).unwrap();
        assert_eq!(
            (summary.rendered, summary.exported, summary.outdated),
            (2, 2, 0)
        );
        assert_eq!(
            s.app
                .export_folder(target(&view, Network::YouTube).last.as_ref().unwrap()),
            PathBuf::from("memory").join(package).join("YouTube")
        );
    }

    #[test]
    fn a_new_title_replaces_the_exported_video_and_outdates_the_export() {
        let s = rendered();
        let view = generated(&s);
        done(
            &s.app,
            s.app.start_export(&view, &[Network::YouTube]).unwrap(),
        );
        s.app
            .edit_metadata(
                s.project.id,
                Network::YouTube,
                VideoMetadataDraft {
                    title: "A better title".into(),
                    description: "In 1969 a probe went silent.".into(),
                    tags: vec!["nasa".into()],
                },
            )
            .unwrap();
        let view = s.app.export_view(s.project.id).unwrap();
        let youtube = target(&view, Network::YouTube);
        assert!(youtube.last.is_some() && !youtube.last_current);
        assert_eq!(s.app.export_summary(s.project.id).unwrap().outdated, 1);

        done(
            &s.app,
            s.app.start_export(&view, &[Network::YouTube]).unwrap(),
        );
        assert_eq!(
            s.exports.names(&view.package, Network::YouTube),
            ["A better title.mp4", "metadata.txt"],
            "the old video is gone"
        );
    }

    #[test]
    fn a_title_changed_only_in_case_keeps_the_video() {
        assert!(same_file_name("The Moon.mp4", "THE MOON.mp4"));
        assert!(same_file_name("Ação.mp4", "AÇÃO.mp4"));
        assert!(!same_file_name("The Moon.mp4", "The Moons.mp4"));
        let s = rendered();
        let view = generated(&s);
        done(
            &s.app,
            s.app.start_export(&view, &[Network::YouTube]).unwrap(),
        );
        s.app
            .edit_metadata(
                s.project.id,
                Network::YouTube,
                VideoMetadataDraft {
                    title: "THE PROBE NOBODY FOUND".into(),
                    description: "In 1969 a probe went silent.".into(),
                    tags: vec!["nasa".into()],
                },
            )
            .unwrap();
        let view = s.app.export_view(s.project.id).unwrap();
        done(
            &s.app,
            s.app.start_export(&view, &[Network::YouTube]).unwrap(),
        );
        // On Windows both names are one file: removing the old one would
        // remove the new one.
        assert!(s.exports.exists(
            &view.package,
            Network::YouTube,
            "The probe nobody found.mp4"
        ));
        assert!(s.exports.exists(
            &view.package,
            Network::YouTube,
            "THE PROBE NOBODY FOUND.mp4"
        ));
    }

    #[test]
    fn a_retried_export_keeps_newer_exports_and_refuses_a_new_render() {
        let s = rendered();
        let view = generated(&s);
        // The first export fails on YouTube.
        s.held.fail.store(true, Ordering::SeqCst);
        let old = s
            .app
            .start_export(&view, &[Network::YouTube, Network::TikTok])
            .unwrap();
        assert_eq!(wait_done(&s.app, old).state(), JobState::Failed);
        s.held.fail.store(false, Ordering::SeqCst);

        // A newer export writes YouTube with a new title.
        s.app
            .edit_metadata(
                s.project.id,
                Network::YouTube,
                VideoMetadataDraft {
                    title: "A better title".into(),
                    description: "In 1969 a probe went silent.".into(),
                    tags: vec!["nasa".into()],
                },
            )
            .unwrap();
        let view = s.app.export_view(s.project.id).unwrap();
        done(
            &s.app,
            s.app.start_export(&view, &[Network::YouTube]).unwrap(),
        );

        // Retrying the old one leaves YouTube as the newer export wrote it.
        s.app.retry_job(old).unwrap();
        done(&s.app, old);
        assert_eq!(
            s.exports.names(&view.package, Network::YouTube),
            ["A better title.mp4", "metadata.txt"]
        );
        assert_eq!(s.exports.names(&view.package, Network::TikTok).len(), 2);
        let view = s.app.export_view(s.project.id).unwrap();
        assert!(view.targets.iter().all(|target| target.last_current));

        // After a new render, an old export job no longer matches it.
        let view = s.app.export_view(s.project.id).unwrap();
        // TikTok's file goes while YouTube's is being copied.
        s.hold_exports(true);
        let stale = s.app.start_export(&view, &view.exportable()).unwrap();
        s.h.files.remove(s.project.id, "render-tiktok.mp4").unwrap();
        s.hold_exports(false);
        assert_eq!(wait_done(&s.app, stale).state(), JobState::Failed);
        render_all(&s.app, s.project.id);
        s.app.retry_job(stale).unwrap();
        let job = wait_done(&s.app, stale);
        assert_eq!(job.state(), JobState::Failed);
        assert!(
            job.failure().unwrap().detail.contains("rendered again"),
            "{:?}",
            job.failure()
        );
    }

    #[test]
    fn rendering_and_exporting_wait_for_each_other() {
        let s = rendered();
        let view = generated(&s);

        s.h.media.render_hold.store(true, Ordering::SeqCst);
        let review = checked(&s.app, s.project.id);
        let render = s.app.start_render(&review, &review.renderable()).unwrap();
        assert!(matches!(
            s.app.start_export(&view, &[Network::YouTube]),
            Err(ExportError::Rendering)
        ));
        s.h.media.render_hold.store(false, Ordering::SeqCst);
        done(&s.app, render);

        s.held.hold.store(true, Ordering::SeqCst);
        let view = s.app.export_view(s.project.id).unwrap();
        let export = s.app.start_export(&view, &[Network::YouTube]).unwrap();
        let review = checked(&s.app, s.project.id);
        assert!(matches!(
            s.app.start_render(&review, &review.renderable()),
            Err(RenderError::Exporting)
        ));
        s.held.hold.store(false, Ordering::SeqCst);
        done(&s.app, export);
    }

    #[test]
    fn the_disclosure_outdates_an_export_written_without_it() {
        let s = rendered();
        let view = generated(&s);
        done(
            &s.app,
            s.app.start_export(&view, &[Network::YouTube]).unwrap(),
        );
        assert!(target(&s.app.export_view(s.project.id).unwrap(), Network::YouTube).last_current);
        let narrator = s
            .app
            .personas()
            .unwrap()
            .into_iter()
            .find(|p| p.details.name() == "Documentary Narrator (en-US)")
            .unwrap();
        let mut flagged = narrator.clone();
        flagged.details = PersonaDetails::validate(PersonaDraft {
            realistic_voice: true,
            ..PersonaDraft::from(&narrator.details)
        })
        .unwrap();
        PersonaRepository::save(&*s.h.db, &flagged).unwrap();
        let view = s.app.export_view(s.project.id).unwrap();
        assert!(view.disclosure);
        assert!(!target(&view, Network::YouTube).last_current);
    }

    #[test]
    fn a_network_without_a_render_cannot_export() {
        let s = rendered();
        add_account(
            &s.app,
            &s.project,
            Network::X,
            NetworkAccountDraft::default(),
        );
        let view = s.app.export_view(s.project.id).unwrap();
        let x = target(&view, Network::X);
        assert_eq!(x.block(), Some(ExportBlock::NoRender));
        assert!(matches!(
            s.app.start_export(&view, &[Network::X]),
            Err(ExportError::Blocked)
        ));
    }

    #[test]
    fn a_file_that_is_gone_is_not_ready_and_an_older_screen_cannot_export_it() {
        let s = rendered();
        let ready = generated(&s);
        assert_eq!(target(&ready, Network::YouTube).block(), None);
        let file = target(&ready, Network::YouTube).render.clone().unwrap();
        s.h.files.remove(s.project.id, &file.file).unwrap();

        let view = s.app.export_view(s.project.id).unwrap();
        let youtube = target(&view, Network::YouTube);
        assert_eq!(youtube.block(), Some(ExportBlock::FileGone));
        assert!(!youtube.render_current && !youtube.render_outdated());
        assert_eq!(view.exportable(), [Network::TikTok]);
        let summary = s.app.export_summary(s.project.id).unwrap();
        assert_eq!((summary.rendered, summary.gone), (2, 1));

        // The screen read before still offers it.
        let jobs = s.app.jobs().len();
        for chosen in [vec![Network::YouTube], ready.exportable()] {
            assert!(matches!(
                s.app.start_export(&ready, &chosen),
                Err(ExportError::FileGone)
            ));
        }
        assert_eq!(s.app.jobs().len(), jobs, "nothing queued");
        done(
            &s.app,
            s.app.start_export(&view, &view.exportable()).unwrap(),
        );
    }

    #[test]
    fn a_file_gone_without_its_texts_says_that_it_is_gone() {
        let s = rendered();
        s.h.files
            .remove(s.project.id, "render-youtube.mp4")
            .unwrap();
        let view = s.app.export_view(s.project.id).unwrap();
        let block = |network| target(&view, network).block();
        assert_eq!(block(Network::YouTube), Some(ExportBlock::FileGone));
        assert_eq!(block(Network::TikTok), Some(ExportBlock::NoMetadata));
    }

    #[test]
    fn a_file_gone_once_it_was_exported_asks_for_nothing_on_publish() {
        let s = rendered();
        let view = generated(&s);
        done(
            &s.app,
            s.app.start_export(&view, &view.exportable()).unwrap(),
        );
        s.h.files
            .remove(s.project.id, "render-youtube.mp4")
            .unwrap();
        let summary = s.app.export_summary(s.project.id).unwrap();
        assert_eq!(
            (summary.rendered, summary.exported, summary.gone),
            (2, 2, 0),
            "the package has it"
        );
        assert_eq!(s.app.render_summary(s.project.id).unwrap().gone, 1);

        // Its texts change: the export is of the former ones, and misses
        // the file, until its post is up.
        s.app
            .edit_metadata(
                s.project.id,
                Network::YouTube,
                VideoMetadataDraft {
                    title: "A better title".into(),
                    description: "In 1969 a probe went silent.".into(),
                    tags: vec!["nasa".into()],
                },
            )
            .unwrap();
        assert_eq!(s.app.export_summary(s.project.id).unwrap().gone, 1);
        let link = "https://www.youtube.com/shorts/dQw4w9WgXcQ";
        s.app
            .mark_posted(s.project.id, Network::YouTube, link, false)
            .unwrap();
        assert_eq!(s.app.export_summary(s.project.id).unwrap().gone, 0);
    }

    #[test]
    fn a_file_of_an_earlier_cut_exports_and_says_so() {
        let s = rendered();
        generated(&s);
        let mut editor = s.app.open_editor(s.project.id).unwrap();
        s.app
            .edit(
                &mut editor,
                crate::EditAction::SetCaptionStyle(bardo_domain::CaptionStyle::Punch),
            )
            .unwrap();
        let view = s.app.export_view(s.project.id).unwrap();
        assert!(view.exportable().len() == 2);
        for network in [Network::YouTube, Network::TikTok] {
            let target = target(&view, network);
            assert!(target.render_outdated() && !target.file_gone);
        }
        done(
            &s.app,
            s.app.start_export(&view, &view.exportable()).unwrap(),
        );
        // One never rendered is neither.
        add_account(
            &s.app,
            &s.project,
            Network::X,
            NetworkAccountDraft::default(),
        );
        let view = s.app.export_view(s.project.id).unwrap();
        assert!(!target(&view, Network::X).render_outdated());
    }

    #[test]
    fn a_file_being_rendered_again_is_neither_gone_nor_out_of_date() {
        let s = rendered();
        generated(&s);
        // YouTube's shows an earlier cut, and is gone too.
        let mut editor = s.app.open_editor(s.project.id).unwrap();
        s.app
            .edit(
                &mut editor,
                crate::EditAction::SetCaptionStyle(bardo_domain::CaptionStyle::Punch),
            )
            .unwrap();
        let review = checked(&s.app, s.project.id);
        let youtube = (review.targets.iter())
            .find(|target| target.network == Network::YouTube)
            .unwrap()
            .account;
        s.h.media.render_hold.store(true, Ordering::SeqCst);
        let render = s.app.start_render(&review, &[youtube]).unwrap();
        let of_youtube = || {
            let view = s.app.export_view(s.project.id).unwrap();
            let again = target(&view, Network::YouTube);
            (again.block(), again.file_gone, again.render_outdated())
        };
        let writing = (Some(ExportBlock::Rendering), false, false);
        assert_eq!(of_youtube(), writing, "of an earlier cut");
        for file in ["render-youtube.mp4", "render-tiktok.mp4"] {
            s.h.files.remove(s.project.id, file).unwrap();
        }
        assert_eq!(of_youtube(), writing, "gone");
        let view = s.app.export_view(s.project.id).unwrap();
        // The render leaves TikTok's file alone, and that one is gone.
        assert!(target(&view, Network::TikTok).file_gone);
        let review = s.app.render_review(s.project.id).unwrap();
        let gone: Vec<Network> = (review.targets.iter())
            .filter(|target| target.file_gone)
            .map(|target| target.network)
            .collect();
        assert_eq!(gone, [Network::TikTok]);

        s.h.media.render_hold.store(false, Ordering::SeqCst);
        done(&s.app, render);
        let view = s.app.export_view(s.project.id).unwrap();
        assert_eq!(target(&view, Network::YouTube).block(), None);
    }

    #[test]
    fn a_realistic_voice_adds_the_disclosure_to_the_screen_and_each_file() {
        let s = rendered();
        assert!(!s.app.needs_disclosure(s.project.id).unwrap());
        // Flag the channel's narrator.
        let narrator = s
            .app
            .personas()
            .unwrap()
            .into_iter()
            .find(|p| p.details.name() == "Documentary Narrator (en-US)")
            .unwrap();
        let mut flagged = narrator.clone();
        flagged.details = PersonaDetails::validate(PersonaDraft {
            realistic_voice: true,
            ..PersonaDraft::from(&narrator.details)
        })
        .unwrap();
        PersonaRepository::save(&*s.h.db, &flagged).unwrap();

        let view = generated(&s);
        assert!(view.disclosure);
        done(
            &s.app,
            s.app
                .start_export(&view, &[Network::YouTube, Network::TikTok])
                .unwrap(),
        );
        for network in [Network::YouTube, Network::TikTok] {
            let text = String::from_utf8(
                s.exports
                    .read(&view.package, network, METADATA_FILE)
                    .unwrap(),
            )
            .unwrap();
            assert!(text.contains(&s.app.disclosure_text(network)), "{text}");
        }
        assert_ne!(
            s.app.disclosure_text(Network::YouTube),
            s.app.disclosure_text(Network::X)
        );
    }

    #[test]
    fn generating_needs_accounts_a_key_and_no_running_job() {
        let h = Harness::new();
        let mut app = h.start();
        let (project, _) = h.drawn_project(&app);
        assert!(matches!(
            app.generate_metadata(project.id, BudgetConsent::Ask),
            Err(ExportError::NoAccounts)
        ));
        add_account(
            &app,
            &project,
            Network::Kick,
            NetworkAccountDraft::default(),
        );
        app.remove_provider_key(Provider::Claude).unwrap();
        assert!(matches!(
            app.generate_metadata(project.id, BudgetConsent::Ask),
            Err(ExportError::MissingKey(Provider::Claude))
        ));
        app.save_provider_key(Provider::Claude, CLAUDE_KEY).unwrap();
        h.text.hold();
        h.text
            .answers
            .lock()
            .unwrap()
            .push(answer(serde_json::json!([
                {"network": "kick", "title": "The probe", "description": "", "tags": ["space"]}
            ])));
        let job = app
            .generate_metadata(project.id, BudgetConsent::Ask)
            .unwrap();
        assert!(matches!(
            app.generate_metadata(project.id, BudgetConsent::Ask),
            Err(ExportError::Busy)
        ));
        h.text.let_go();
        done(&app, job);
        let view = app.export_view(project.id).unwrap();
        let kick = target(&view, Network::Kick);
        assert_eq!(kick.metadata.as_ref().unwrap().title(), "The probe");
        assert_eq!(kick.block(), Some(ExportBlock::NoRender));
    }

    #[test]
    fn an_answer_without_any_network_asked_fails_the_job() {
        let s = rendered();
        s.h.text
            .answers
            .lock()
            .unwrap()
            .push(answer(serde_json::json!([
                {"network": "x", "title": "", "description": "Hi", "tags": []}
            ])));
        let job = wait_done(
            &s.app,
            s.app
                .generate_metadata(s.project.id, BudgetConsent::Ask)
                .unwrap(),
        );
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(
            job.failure().map(|failure| failure.kind),
            Some(JobFailureKind::UnexpectedAnswer)
        );
        let view = s.app.export_view(s.project.id).unwrap();
        assert!(view.targets.iter().all(|t| t.metadata.is_none()));
    }

    #[test]
    fn a_cancelled_metadata_job_that_still_stops_keeps_it_busy_and_its_answer_is_saved() {
        use crate::testing::arriving;

        let s = rendered();
        let asked = s.h.text.requests().len();
        s.h.text.answers.lock().unwrap().push(youtube_and_tiktok());
        let id = arriving::cancelled(&s.app, &s.h.text, || {
            s.app
                .generate_metadata(s.project.id, BudgetConsent::Ask)
                .unwrap()
        });

        // No second request beside the one still out, from the stage or
        // from Jobs.
        assert!(matches!(
            s.app.generate_metadata(s.project.id, BudgetConsent::Ask),
            Err(ExportError::Busy)
        ));
        arriving::retry_refused(&s.app, id);

        // The answer arrives whole: it is paid for, and this is the
        // metadata the job was started to write.
        arriving::lands(&s.app, &s.h.text, id);
        let view = s.app.export_view(s.project.id).unwrap();
        assert_eq!(
            target(&view, Network::YouTube)
                .metadata
                .as_ref()
                .unwrap()
                .title(),
            "The probe nobody found"
        );

        // Run again, the job finds its metadata: Claude is not asked twice.
        assert_eq!(arriving::retried(&s.app, id).state(), JobState::Done);
        assert_eq!(s.h.text.requests().len(), asked + 1);
    }
}
