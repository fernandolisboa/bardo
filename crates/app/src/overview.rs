//! The open project at a glance (Overview): its videos in progress, each
//! with the stage it is at and the step that moves it on, the ideas that
//! wait for the user, its channels, this month's spending and narrators.
//!
//! The next step is derived from the stages ([`project_stages`]) and the
//! video's publications, in one function, [`next_step`].

use std::collections::{HashMap, HashSet};
use std::time::SystemTime;

pub use bardo_domain::StepKind;
use bardo_domain::{
    Channel, ChannelId, MetricsSnapshot, Money, Publication, PublicationId, Theme, ThemeId,
    ThemeStatus, UploadStatus, VideoFormat, VideoProjectId, latest_of_each,
};

use crate::{
    AppError, Bardo, Lead, Pictured, SpendEstimate, Stage, StageNote, StageState, StageStatus,
    Text, highlight_stages, project_stages,
};

/// What moves a video on, or why nothing does yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NextStep {
    /// Something for the user to do.
    Do(NextAction),
    /// A job of the stage runs (or the upload goes to the network): nothing
    /// to do until it ends.
    Working(Stage),
    /// Exported or uploaded, and waiting to go out: Bardo publishes it at
    /// `at`, or the network makes it public then. `None` when the time is
    /// not known (a post the network holds for its own review).
    WaitingOnPost { at: Option<SystemTime> },
    /// Posted: no longer in progress.
    Finished,
}

impl NextStep {
    /// Whether the video still counts as in progress.
    pub fn in_progress(&self) -> bool {
        *self != NextStep::Finished
    }

    /// The stage the step is at; `None` once posted or while waiting.
    pub fn stage(&self) -> Option<Stage> {
        match self {
            NextStep::Do(action) => Some(action.stage),
            NextStep::Working(stage) => Some(*stage),
            NextStep::WaitingOnPost { .. } | NextStep::Finished => None,
        }
    }
}

/// A step for the user, where it is done and what it would cost.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextAction {
    /// The stage to open; Edit opens the editor.
    pub stage: Stage,
    pub step: StepKind,
    /// What the step would spend, when it calls a paid provider.
    pub estimate: Option<SpendEstimate>,
    /// What the finals of the drafts it makes would spend after it (#617),
    /// when the step animates clips as drafts first.
    pub finals: Option<SpendEstimate>,
}

/// What generating the next step would cost, from the stages' own views;
/// `None` where a step calls nothing paid or its view had no estimate.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StepEstimates {
    pub script: Option<SpendEstimate>,
    pub narration: Option<SpendEstimate>,
    pub plan: Option<SpendEstimate>,
    /// Writing the custom and 3D scenes that wait (#741, #736), as it usually goes.
    pub custom: Option<SpendEstimate>,
    pub images: Option<SpendEstimate>,
    pub clips: Option<SpendEstimate>,
    /// The finals the clips' drafts will need afterwards (#617).
    pub clip_finals: Option<SpendEstimate>,
}

/// Where a video's posts stand, from its publications.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Posts {
    /// An upload on its way: queued, uploading or processing.
    pub sending: bool,
    /// A post that waits to go out, with when, if known.
    pub waiting: Option<Option<SystemTime>>,
    /// A post on the network.
    pub posted: bool,
    /// When the first of its posts went up.
    pub since: Option<SystemTime>,
}

impl Posts {
    pub fn of(publications: &[Publication]) -> Self {
        let mut posts = Posts::default();
        for publication in publications {
            if publication.is_posted() {
                posts.since = earliest(posts.since, Some(publication.posted_at));
            }
            let Some(upload) = publication.upload() else {
                posts.posted |= publication.is_posted();
                continue;
            };
            match upload.status {
                UploadStatus::Queued if publication.due().is_some() => {
                    let at = publication.due();
                    posts.waiting = Some(earliest(posts.waiting.flatten(), at));
                }
                UploadStatus::Queued | UploadStatus::Uploading | UploadStatus::Processing => {
                    posts.sending = true;
                }
                UploadStatus::Scheduled => {
                    posts.waiting = Some(earliest(posts.waiting.flatten(), upload.publish_at));
                }
                _ => posts.posted |= publication.is_posted(),
            }
        }
        posts
    }

    /// Whether the video is posted and nothing of it is still on its way:
    /// what [`next_step`] calls finished, known without its stages.
    pub fn finished(&self) -> bool {
        self.posted && !self.sending && self.waiting.is_none()
    }
}

fn earliest(a: Option<SystemTime>, b: Option<SystemTime>) -> Option<SystemTime> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// The step that moves a video on: its posts first (sending, waiting to go
/// out, or posted and done), then the first stage, in order, that waits on
/// the user; a stage at work holds the video until it ends. The editor is a
/// step only while the render waits for a cut, and images or clips left to
/// make stop being one once the render has run. With every stage done and
/// nothing posted, the step is to post it.
pub fn next_step(stages: &[StageStatus], posts: Posts, estimates: &StepEstimates) -> NextStep {
    if posts.sending {
        return NextStep::Working(Stage::Publish);
    }
    if let Some(at) = posts.waiting {
        return NextStep::WaitingOnPost { at };
    }
    if posts.posted {
        return NextStep::Finished;
    }
    let edit_open = stages
        .iter()
        .any(|status| status.stage == Stage::Edit && status.state != StageState::Locked);
    let moved_past_gaps = stages.iter().any(|status| {
        status.stage == Stage::Render
            && !matches!(status.state, StageState::Locked | StageState::Open)
    });
    for status in stages {
        let action = |step: StepKind| {
            let estimate = match step {
                StepKind::WriteScript | StepKind::RewriteScript => estimates.script.clone(),
                StepKind::RecordNarration | StepKind::RecordAgain => estimates.narration.clone(),
                StepKind::PlanScenes | StepKind::PlanAgain => estimates.plan.clone(),
                StepKind::WriteCustomScenes(_) => estimates.custom.clone(),
                StepKind::DrawImages(_) => estimates.images.clone(),
                StepKind::AnimateClips(_) => estimates.clips.clone(),
                _ => None,
            };
            let finals = match step {
                StepKind::AnimateClips(_) => estimates.clip_finals.clone(),
                _ => None,
            };
            NextStep::Do(NextAction {
                stage: status.stage,
                step,
                estimate,
                finals,
            })
        };
        match status.state {
            StageState::Working => return NextStep::Working(status.stage),
            StageState::Done | StageState::Optional => continue,
            StageState::Locked => {
                if status.stage == Stage::Render
                    && status.note == StageNote::After(Stage::Edit)
                    && edit_open
                {
                    return NextStep::Do(NextAction {
                        stage: Stage::Edit,
                        step: StepKind::BuildCut,
                        estimate: None,
                        finals: None,
                    });
                }
                continue;
            }
            StageState::Attention | StageState::Open | StageState::Partial => {}
        }
        if status.stage == Stage::Edit {
            continue;
        }
        // Images or clips left to make once a cut went to the render (built
        // with stills in their place) are optional: the video moved on.
        if moved_past_gaps
            && matches!(
                status.note,
                StageNote::Images { .. } | StageNote::Clips { .. }
            )
        {
            continue;
        }
        let step = match status.note {
            StageNote::DossierWaiting(n) => StepKind::ReviewDossier(n),
            StageNote::HighlightStopped => StepKind::CutHighlight,
            StageNote::BriefToConfirm => StepKind::ConfirmBrief,
            StageNote::BriefClaimsChanged(n) => StepKind::DecideClaims(n),
            StageNote::BriefIncomplete => StepKind::CompleteBrief,
            StageNote::ScriptMissing => StepKind::WriteScript,
            StageNote::ScriptToReview => StepKind::ReviewScript,
            StageNote::ScriptBriefChanged => StepKind::RewriteScript,
            StageNote::NarrationMissing => StepKind::RecordNarration,
            StageNote::NarrationStale => StepKind::RecordAgain,
            StageNote::TakesFlagged(n) => StepKind::FixTakes(n),
            StageNote::ScenesMissing => StepKind::PlanScenes,
            StageNote::ScenesToPlace => StepKind::PlaceScenes,
            StageNote::ScenesStale => StepKind::PlanAgain,
            StageNote::CustomToWrite(n) => StepKind::WriteCustomScenes(n),
            StageNote::CustomWords(n) => StepKind::CheckWords(n),
            StageNote::CustomToFilm(n) => StepKind::FilmScenes(n),
            StageNote::ThreeDToSetUp(n) => StepKind::SetUpThreeD(n),
            StageNote::ThreeDToDraw(n) => StepKind::DrawThreeD(n),
            StageNote::ImagesToReview(n) => StepKind::ReviewImages(n),
            StageNote::Images { done, total } => StepKind::DrawImages(total.saturating_sub(done)),
            StageNote::ClipsToReview(n) => StepKind::ReviewClips(n),
            StageNote::Clips { done, total } => StepKind::AnimateClips(total.saturating_sub(done)),
            StageNote::RenderReady => StepKind::Render,
            StageNote::RenderOutdated(_) | StageNote::FileGone(_) => StepKind::RenderAgain,
            StageNote::RenderStopped => StepKind::ResumeRender,
            StageNote::ExportReady => StepKind::Export,
            StageNote::ExportOutdated(_) => StepKind::ExportAgain,
            StageNote::Exported(_) => StepKind::ExportRest,
            StageNote::ExportStopped => StepKind::ResumeExport,
            // Notes of a stage at work, done or locked: never reached here.
            _ => continue,
        };
        return action(step);
    }
    NextStep::Do(NextAction {
        stage: Stage::Publish,
        step: StepKind::Post,
        estimate: None,
        finals: None,
    })
}

/// A video of the open project that is not posted yet.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoInProgress {
    pub id: VideoProjectId,
    pub title: String,
    pub channel: ChannelId,
    pub channel_name: String,
    pub format: VideoFormat,
    pub is_ad: bool,
    pub is_highlight: bool,
    /// Every stage of it, in order: the line of segments under its title.
    pub stages: Vec<StageStatus>,
    /// Where the stage of its next step stands ("Clips, 7 of 14").
    pub status: Option<StageStatus>,
    pub next: NextStep,
    /// The picture that stands for it, in its folder, for its miniature
    /// (#400); `None` before its plan has one.
    pub picture: Option<Pictured>,
    pub created_at: SystemTime,
    /// When the user touched it last: when it was opened last, or created
    /// for a video never opened (#397).
    pub touched_at: SystemTime,
}

/// A video as the video list shows it (#400): any video of the open
/// project, or a loose one, in progress or posted.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoListed {
    pub id: VideoProjectId,
    pub title: String,
    /// Its channel; `None` for a loose video.
    pub channel: Option<ChannelId>,
    pub channel_name: Option<String>,
    pub format: VideoFormat,
    pub is_ad: bool,
    /// Taken from a source video (#709).
    pub is_highlight: bool,
    /// An ad made to try a product's concept (#283).
    pub is_concept: bool,
    /// The picture that stands for it, for its miniature.
    pub picture: Option<Pictured>,
    pub created_at: SystemTime,
    /// How its posts did, once it is posted and nothing of it is still on
    /// its way; `None` while it is in progress.
    pub posted: Option<VideoPosted>,
}

/// A published video in the list (#901).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoPosted {
    /// When the first of its posts went up.
    pub at: Option<SystemTime>,
    /// The latest views of its posts, added up; `None` while no sync has
    /// read any.
    pub views: Option<u64>,
}

impl VideoPosted {
    /// A video's posts with the latest numbers read of each.
    fn of(
        posts: Posts,
        publications: &[Publication],
        latest: &HashMap<PublicationId, MetricsSnapshot>,
    ) -> Self {
        let views = publications
            .iter()
            .filter_map(|post| latest.get(&post.id))
            .map(|snapshot| snapshot.views)
            .reduce(u64::saturating_add);
        Self {
            at: posts.since,
            views,
        }
    }
}

/// Where a listed video stands ([`Bardo::video_progress`]): read per
/// video, after the list shows, because a video's stages are costly to
/// read.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoProgress {
    /// Every stage of it, in order.
    pub stages: Vec<StageStatus>,
    /// Where the stage of its next step stands.
    pub status: Option<StageStatus>,
    pub next: NextStep,
    /// When the first of its posts went up, once it is posted.
    pub posted_at: Option<SystemTime>,
}

/// Where a listed video stands, in the words of its row
/// ([`Bardo::video_standing`], #640): a video in progress shows its
/// stages as a line with the stage of its next step said under it, and
/// that step; a posted one shows no line, as no stage of it waits, only
/// that it is posted and since when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoStanding {
    /// Whether its stages show as a line.
    pub line: bool,
    /// Its stage and state ("Narration: Not recorded yet"), or that it
    /// is posted ("Posted").
    pub state: Option<String>,
    /// The day it was posted ("October 4, 2026"), when known.
    pub since: Option<String>,
    /// Its next step as a sentence of its own ("Next step: record the
    /// narration"), or why there is nothing to do; `None` once posted.
    pub waiting: Option<String>,
    /// The same under a heading that already says *Next step*: the step
    /// alone ("Record the narration").
    pub step: Option<String>,
}

/// `text` with its first letter in capitals: a step ("record the
/// narration") where it starts a line.
pub(crate) fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

/// The ideas of the open project that wait for the user.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IdeasWaiting {
    /// Suggested themes no ranking has scored yet.
    pub unranked: usize,
    /// Suggested themes ranked and waiting to be approved or discarded.
    pub ranked: usize,
    /// Approved themes whose video is gone.
    pub approved_without_video: usize,
}

/// Whether `theme` waits for the user: to be ranked, to be approved or
/// discarded, or for a video, its own gone. `started` are the ideas with
/// one.
fn idea_waits(theme: &Theme, started: &HashSet<ThemeId>) -> bool {
    match theme.status() {
        ThemeStatus::Suggested => true,
        ThemeStatus::Approved => !started.contains(&theme.id),
        _ => false,
    }
}

impl IdeasWaiting {
    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }

    /// Every idea that waits, whatever it waits for: the count on the
    /// navigation's Ideas entry.
    pub fn total(&self) -> usize {
        self.unranked + self.ranked + self.approved_without_video
    }
}

/// The counts the navigation shows beside its entries (#398): what the
/// Overview lists of the open project, as two numbers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NavCounts {
    /// The ideas that wait for the user, on Ideas.
    pub ideas: usize,
    /// The videos in progress, on Videos.
    pub videos: usize,
}

/// A video of the open project that may still be in progress: one that is
/// not archived and not simply posted, with where its posts stand.
struct Unposted {
    /// Its channel, as an index of the project's channels.
    channel: usize,
    video: bardo_domain::VideoProject,
    posts: Posts,
}

/// Everything Overview shows of the open project.
#[derive(Debug, Clone, PartialEq)]
pub struct OverviewView {
    /// Newest first.
    pub videos: Vec<VideoInProgress>,
    pub ideas: IdeasWaiting,
    pub channels: Vec<Channel>,
    /// What the project's work spent this month.
    pub spent: Money,
    /// The month's budget closest to its limit, among those the project's
    /// work can count against (#873); `None` without a budget.
    pub closest_budget: Option<crate::BudgetStanding>,
    /// The narrators the project's channels speak with by default, each
    /// once, by name.
    pub narrators: Vec<String>,
    /// For each channel whose newest video in progress is much like its
    /// last ones, that video's notice (#476), in the channels' order.
    pub alike: Vec<crate::VarietyNotice>,
}

impl OverviewView {
    /// The video the Overview features: the one touched last (#397,
    /// docs/spec/interface-styles.md, "The primary action"). Two touched
    /// at the same instant keep the list's order, newest first.
    pub fn featured(&self) -> Option<&VideoInProgress> {
        self.videos
            .iter()
            .rev()
            .max_by_key(|video| video.touched_at)
    }

    /// The videos listed under the featured one, newest first.
    pub fn others(&self) -> impl Iterator<Item = &VideoInProgress> {
        let featured = self.featured().map(|video| video.id);
        self.videos
            .iter()
            .filter(move |video| Some(video.id) != featured)
    }

    /// How the button that opens `video` ranks: the featured video's next
    /// step may lead the screen; every other button, and the featured
    /// video's while it has nothing to do, is quiet.
    pub fn step_rank(&self, video: VideoProjectId) -> StepRank {
        match self.featured() {
            Some(featured) if featured.id == video && matches!(featured.next, NextStep::Do(_)) => {
                StepRank::Leads(Lead::NextStep)
            }
            _ => StepRank::Quiet,
        }
    }
}

/// How a video's button on the Overview ranks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepRank {
    /// It may be the screen's primary action, as this lead.
    Leads(Lead),
    Quiet,
}

impl Bardo {
    /// Notes that the user opened `video` now: the Overview features the
    /// video touched last. Best effort: a video that cannot be noted
    /// keeps its place.
    pub fn video_opened(&self, video: VideoProjectId) {
        let now = crate::publications::whole_millis(bardo_domain::now());
        if let Err(error) = self.themes.project_opened(video, now) {
            tracing::warn!("a video's opening was not noted: {error}");
        }
    }

    /// The video Bardo opens on, when the profile's start screen is the
    /// last video open (#404): the one opened last among the videos the
    /// video list shows (the open project's, or the loose ones), archived
    /// ones left out. `None` opens on the Overview: the choice is the
    /// Overview, no video was ever opened, or the one opened last is put
    /// away or in another project.
    pub fn start_video(&self) -> Option<VideoProjectId> {
        if self.profile.start_screen != bardo_domain::StartScreen::LastVideo {
            return None;
        }
        let (last, _) = self
            .themes
            .opened_projects(self.profile.id)
            .ok()?
            .into_iter()
            .max_by_key(|(_, at)| *at)?;
        let listed = self.video_list(false).ok()?;
        listed.iter().any(|video| video.id == last).then_some(last)
    }

    /// The open project's color: what the accent takes when it is the
    /// project's, and a placeholder's swatch. `None` with no project open.
    pub fn open_project_color(&self) -> Option<bardo_domain::ProjectColor> {
        if self.loose_open() {
            return None;
        }
        self.open_project()
            .ok()
            .flatten()
            .map(|project| project.details.color())
    }

    /// The ideas that wait and the videos not posted yet, over `channels`:
    /// what the Overview lists and the navigation counts, read once for
    /// both so the two never disagree.
    fn waiting_work(
        &self,
        channels: &[Channel],
    ) -> Result<(IdeasWaiting, Vec<Unposted>), AppError> {
        let mut ideas = IdeasWaiting::default();
        let mut unposted = Vec::new();
        // An archived video is put away: it is not in progress (#336).
        let archived = self.archived_videos();
        for (index, channel) in channels.iter().enumerate() {
            let projects = self.themes.projects(channel.id)?;
            let started: HashSet<_> = projects.iter().filter_map(|video| video.theme).collect();
            for theme in self.themes.themes(channel.id)? {
                if !idea_waits(&theme, &started) {
                    continue;
                }
                match theme.status() {
                    ThemeStatus::Suggested if theme.ranking().is_some() => ideas.ranked += 1,
                    ThemeStatus::Suggested => ideas.unranked += 1,
                    _ => ideas.approved_without_video += 1,
                }
            }
            for video in projects {
                if archived.contains(&video.id) {
                    continue;
                }
                // A video already posted is left out before its stages are
                // read: those are the costly part.
                let posts = Posts::of(&self.publications.publications(video.id)?);
                if posts.posted && !posts.sending && posts.waiting.is_none() {
                    continue;
                }
                unposted.push(Unposted {
                    channel: index,
                    video,
                    posts,
                });
            }
        }
        Ok((ideas, unposted))
    }

    /// The counts beside the navigation's entries: the ideas waiting and
    /// the videos in progress of the open project, as the Overview lists
    /// them; zeros without a project. It reads no stage (a video not
    /// posted is in progress whatever its stages say), so it is cheap
    /// enough to ask again whenever the lists may have changed. The one
    /// way the two can differ: a video whose stages cannot be read is
    /// counted here and left out of the Overview's list.
    pub fn nav_counts(&self) -> Result<NavCounts, AppError> {
        let (ideas, unposted) = self.waiting_work(&self.channels()?)?;
        Ok(NavCounts {
            ideas: ideas.total(),
            videos: unposted.len(),
        })
    }

    /// Where Themes shows an idea that waits: its channel and niche. The
    /// one on screen, `shown`, when it has any, then another niche of that
    /// channel, then the first channel with one. `None` when nothing waits
    /// where Themes can show it.
    pub fn where_ideas_wait(
        &self,
        shown: Option<(ChannelId, &str)>,
    ) -> Result<Option<(ChannelId, String)>, AppError> {
        let mut channels = self.channels()?;
        // The rest keep their order.
        channels.sort_by_key(|channel| shown.is_none_or(|(id, _)| id != channel.id));
        for channel in channels {
            let projects = self.themes.projects(channel.id)?;
            let started: HashSet<_> = projects.iter().filter_map(|video| video.theme).collect();
            let mut waiting = self.themes.themes(channel.id)?;
            waiting.retain(|theme| idea_waits(theme, &started));
            if waiting.is_empty() {
                continue;
            }
            let Ok(mut niches) = self.theme_niches(&channel) else {
                continue;
            };
            niches.sort_by_key(|niche| {
                shown.is_none_or(|(id, label)| id != channel.id || niche.label() != label)
            });
            let found = niches
                .into_iter()
                .find(|niche| waiting.iter().any(|it| it.niche.key() == niche.key()));
            if let Some(niche) = found {
                return Ok(Some((channel.id, niche.label().to_owned())));
            }
        }
        Ok(None)
    }

    /// The open project's overview: empty without a project.
    pub fn overview(&self) -> Result<OverviewView, AppError> {
        let channels = self.channels()?;
        let mut videos = Vec::new();
        let opened: std::collections::HashMap<_, _> = self
            .themes
            .opened_projects(self.profile.id)?
            .into_iter()
            .collect();
        let (ideas, unposted) = self.waiting_work(&channels)?;
        let mut in_progress: Vec<Vec<bardo_domain::VideoProject>> =
            vec![Vec::new(); channels.len()];
        for Unposted {
            channel,
            video,
            posts,
        } in unposted
        {
            in_progress[channel].push(video.clone());
            let channel = &channels[channel];
            let Some((stages, estimates)) = self.stages_of(video.id) else {
                continue;
            };
            let next = next_step(&stages, posts, &estimates);
            if !next.in_progress() {
                continue;
            }
            let status = next
                .stage()
                .and_then(|stage| stages.iter().find(|status| status.stage == stage))
                .copied();
            videos.push(VideoInProgress {
                id: video.id,
                title: video.title.clone(),
                channel: channel.id,
                channel_name: channel.details.name().to_owned(),
                // A video moved in from the loose ones keeps its own
                // settings (#341).
                format: video.format(
                    crate::loose::details_of(&*self.themes, &*self.channels, &video)?
                        .map_or(channel.details.format(), |details| details.format()),
                ),
                is_ad: video.is_ad(),
                is_highlight: video.is_highlight(),
                picture: self.video_picture(video.id),
                stages,
                status,
                next,
                created_at: video.created_at,
                touched_at: opened
                    .get(&video.id)
                    .map_or(video.created_at, |at| (*at).max(video.created_at)),
            });
        }
        videos.sort_by_key(|video| std::cmp::Reverse(video.created_at));
        // `projects` lists a channel's videos newest first, and so does
        // this.
        let alike = in_progress
            .iter()
            .filter_map(|videos| self.newest_alike(&videos.iter().collect::<Vec<_>>()))
            .collect();
        let spent = match self.open_project_id()? {
            Some(project) => self
                .costs(self.current_month())
                .ok()
                .and_then(|view| {
                    view.projects
                        .iter()
                        .find(|row| row.project == Some(project))
                        .map(|row| row.amount)
                })
                .unwrap_or_default(),
            None => Money::default(),
        };
        let personas = self.personas().unwrap_or_default();
        let mut narrators = Vec::new();
        for channel in &channels {
            let name = channel
                .details
                .default_persona()
                .and_then(|id| personas.iter().find(|persona| persona.id == id))
                .map(|persona| persona.details.name().to_owned());
            if let Some(name) = name
                && !narrators.contains(&name)
            {
                narrators.push(name);
            }
        }
        Ok(OverviewView {
            videos,
            ideas,
            channels,
            spent,
            closest_budget: self.closest_budget()?,
            narrators,
            alike,
        })
    }

    /// The video list (#400): every video of the open project over all
    /// its channels, or the loose videos with no project open, newest
    /// first; the archived ones alone when `archived`. Each carries the
    /// path of its picture and nothing read from a picture's file, and
    /// whether it is published, with its views. No
    /// stage is read here (those are the costly part, see
    /// [`Bardo::video_progress`]), so a long list shows at once.
    pub fn video_list(&self, archived: bool) -> Result<Vec<VideoListed>, AppError> {
        let put_away = self.archived_videos();
        let mut listed = Vec::new();
        let mut add = |video: bardo_domain::VideoProject,
                       channel: Option<&Channel>,
                       posted: Option<VideoPosted>| {
            if put_away.contains(&video.id) != archived {
                return Ok::<_, AppError>(());
            }
            // A video moved in from the loose ones keeps its own settings
            // (#341), and a loose one has no channel to take them from.
            let details = crate::loose::details_of(&*self.themes, &*self.channels, &video)?;
            let format = video.format(
                details
                    .map(|details| details.format())
                    .or(channel.map(|channel| channel.details.format()))
                    .unwrap_or_default(),
            );
            listed.push(VideoListed {
                id: video.id,
                title: video.title.clone(),
                channel: channel.map(|channel| channel.id),
                channel_name: channel.map(|channel| channel.details.name().to_owned()),
                format,
                is_ad: video.is_ad(),
                is_highlight: video.is_highlight(),
                is_concept: self.is_concept_project(&video),
                picture: self.video_picture(video.id),
                created_at: video.created_at,
                posted,
            });
            Ok(())
        };
        if self.loose_open() {
            for video in self.loose_videos()? {
                let publications = self.publications.publications(video.id)?;
                let posts = Posts::of(&publications);
                let posted = posts.finished().then(|| {
                    // A loose video has no channel to read them all from.
                    let snapshots: Vec<_> = publications
                        .iter()
                        .filter_map(|post| self.publications.snapshots(post.id).ok())
                        .flatten()
                        .collect();
                    VideoPosted::of(posts, &publications, &latest_of_each(&snapshots))
                });
                add(video, None, posted)?;
            }
        } else {
            for channel in self.channels()? {
                let mut posts: HashMap<VideoProjectId, Vec<Publication>> = HashMap::new();
                for post in self.publications.channel_publications(channel.id)? {
                    posts.entry(post.project).or_default().push(post);
                }
                let latest = if posts.values().any(|posts| Posts::of(posts).finished()) {
                    latest_of_each(&self.publications.channel_snapshots(channel.id)?)
                } else {
                    HashMap::new()
                };
                for video in self.themes.projects(channel.id)? {
                    let posted = posts.get(&video.id).and_then(|publications| {
                        let posts = Posts::of(publications);
                        posts
                            .finished()
                            .then(|| VideoPosted::of(posts, publications, &latest))
                    });
                    add(video, Some(&channel), posted)?;
                }
            }
        }
        listed.sort_by_key(|video| std::cmp::Reverse(video.created_at));
        Ok(listed)
    }

    /// When a published video went up and the views it has, as its card
    /// says them: "October 4, 2026", "48K views".
    pub fn posted_facts(&self, posted: VideoPosted) -> Vec<String> {
        let day = posted.at.map(|at| {
            self.catalog
                .date_here(&bardo_domain::local_time(at, &self.zone))
        });
        let views = posted.views.map(|views| match views {
            1 => self.text(Text::VideoListViewsOne).into_owned(),
            _ => self.text_with(
                Text::VideoListViews,
                &[("views", &self.compact_count(views))],
            ),
        });
        day.into_iter().chain(views).collect()
    }

    /// Where `video` stands, for its row of the video list: its stages,
    /// the one its next step is at and that step; `None` when its stages
    /// cannot be read. Costly (it reads every stage's view): a list asks
    /// for one video at a time, after it shows.
    pub fn video_progress(&self, video: VideoProjectId) -> Option<VideoProgress> {
        let (stages, estimates) = self.stages_of(video)?;
        let posts = Posts::of(&self.publications.publications(video).ok()?);
        let next = next_step(&stages, posts, &estimates);
        let status = next
            .stage()
            .and_then(|stage| stages.iter().find(|status| status.stage == stage))
            .copied();
        Some(VideoProgress {
            stages,
            status,
            next,
            posted_at: posts.since.filter(|_| posts.posted),
        })
    }

    /// Where a listed video stands, in the words of its row.
    pub fn video_standing(&self, progress: &VideoProgress) -> VideoStanding {
        if progress.next == NextStep::Finished {
            return self.posted_standing(progress.posted_at);
        }
        VideoStanding {
            line: true,
            state: progress.status.map(|status| {
                format!(
                    "{}: {}",
                    self.text(Text::StageName(status.stage)),
                    self.stage_note(status.note)
                )
            }),
            since: None,
            waiting: Some(self.next_step_label(&progress.next)),
            step: Some(self.next_step_brief(&progress.next)),
        }
    }

    /// Where a posted video stands: that it is, and since when.
    pub fn posted_standing(&self, at: Option<SystemTime>) -> VideoStanding {
        VideoStanding {
            line: false,
            state: Some(self.text(Text::VideoListPosted).into_owned()),
            since: at.map(|at| {
                self.catalog
                    .date_here(&bardo_domain::local_time(at, &self.zone))
            }),
            waiting: None,
            step: None,
        }
    }

    /// The step under a heading that already says *Next step*: the step
    /// alone, as a line of its own ("Record the narration"), or why
    /// there is nothing to do.
    pub fn next_step_heading(&self, next: &NextStep) -> String {
        match next {
            NextStep::Do(action) => capitalized(&self.step_text(action.step)),
            next => self.next_step_text(next),
        }
    }

    /// The same in two short lines at most, for a row that keeps its height
    /// (#1058).
    pub fn next_step_brief(&self, next: &NextStep) -> String {
        match next {
            NextStep::Working(stage) => self.text_with(
                Text::OverviewWorkingBrief,
                &[("stage", &self.text(Text::StageName(*stage)))],
            ),
            NextStep::WaitingOnPost { at: Some(at) } => self.text_with(
                Text::OverviewWaitingAtBrief,
                &[("when", &self.time_here(*at))],
            ),
            next => self.next_step_heading(next),
        }
    }

    fn time_here(&self, at: SystemTime) -> String {
        self.catalog
            .date_time_here(&bardo_domain::local_time(at, &self.zone))
    }

    /// The step as Overview words it: "Next step: animate the scenes
    /// without a clip (7), about $1.40", or why there is nothing to do.
    pub fn next_step_text(&self, next: &NextStep) -> String {
        match next {
            NextStep::Do(action) => {
                let step = self.step_text(action.step);
                let finals = action
                    .finals
                    .as_ref()
                    .map(SpendEstimate::total)
                    .filter(|finals| *finals > Money::default());
                match (&action.estimate, finals) {
                    (Some(estimate), Some(finals)) if estimate.total() > Money::default() => self
                        .text_with(
                            Text::OverviewNextWithFinals,
                            &[
                                ("step", &step),
                                (
                                    "amount",
                                    &self.amount_text(estimate.total(), estimate.at_most()),
                                ),
                                ("finals", &self.money(finals)),
                            ],
                        ),
                    (Some(estimate), None) if estimate.total() > Money::default() => self
                        .text_with(
                            Text::OverviewNextWithCost,
                            &[
                                ("step", &step),
                                (
                                    "amount",
                                    &self.amount_text(estimate.total(), estimate.at_most()),
                                ),
                            ],
                        ),
                    _ => self.text_with(Text::OverviewNextLabel, &[("step", &step)]),
                }
            }
            NextStep::Working(stage) => self.text_with(
                Text::OverviewWorking,
                &[("stage", &self.text(Text::StageName(*stage)))],
            ),
            NextStep::WaitingOnPost { at: Some(at) } => {
                self.text_with(Text::OverviewWaitingAt, &[("when", &self.time_here(*at))])
            }
            NextStep::WaitingOnPost { at: None } | NextStep::Finished => {
                self.text(Text::OverviewWaiting).into_owned()
            }
        }
    }

    /// The step alone, as the featured video words it beside its button:
    /// "Next step: animate the scenes without a clip (7)". The estimate
    /// goes beside the button ([`Bardo::next_step_estimate`]).
    pub fn next_step_label(&self, next: &NextStep) -> String {
        match next {
            NextStep::Do(action) => self.text_with(
                Text::OverviewNextLabel,
                &[("step", &self.step_text(action.step))],
            ),
            _ => self.next_step_text(next),
        }
    }

    /// What the step is expected to cost, as its button shows it ("about
    /// $1.40"); `None` for a step that costs nothing or is not the user's.
    pub fn next_step_estimate(&self, next: &NextStep) -> Option<String> {
        let NextStep::Do(action) = next else {
            return None;
        };
        let estimate = action.estimate.as_ref()?;
        (estimate.total() > Money::default()).then(|| {
            self.about_with_finals(estimate, action.finals.as_ref().map(SpendEstimate::total))
        })
    }

    /// [`Self::next_step_estimate`] where it has two short lines: the
    /// drafts and their finals as two amounts ("~$1.40 + ~$3.00", "up to
    /// $1.40 + ~$3.00").
    pub fn next_step_estimate_brief(&self, next: &NextStep) -> Option<String> {
        let NextStep::Do(action) = next else {
            return None;
        };
        let estimate = action.estimate.as_ref()?;
        let finals = (action.finals.as_ref().map(SpendEstimate::total))
            .filter(|finals| *finals > Money::default());
        let Some(finals) = finals else {
            return self.next_step_estimate(next);
        };
        let drafts = estimate.total();
        (drafts > Money::default()).then(|| {
            let brief = |amount| {
                self.text_with(Text::EstimateAboutBrief, &[("amount", &self.money(amount))])
            };
            let drafts = match estimate.at_most() {
                true => self.amount_text(drafts, true),
                false => brief(drafts),
            };
            // On two lines it breaks after the plus.
            format!("{drafts}\u{a0}+ {}", brief(finals))
        })
    }

    /// "about {amount}", or "up to" it when the estimate is the most the
    /// action may cost (#494), and what the drafts' finals add after it when
    /// there are any (#617): a draft is never shown as the whole price.
    pub fn about_with_finals(&self, estimate: &SpendEstimate, finals: Option<Money>) -> String {
        let amount = self.amount_text(estimate.total(), estimate.at_most());
        match finals.filter(|finals| *finals > Money::default()) {
            Some(finals) => self.text_with(
                Text::OverviewAboutWithFinals,
                &[("amount", &amount), ("finals", &self.money(finals))],
            ),
            None => amount,
        }
    }

    pub(crate) fn step_text(&self, step: StepKind) -> String {
        let n = |text: Text, n: usize| self.text_with(text, &[("n", &n.to_string())]);
        let plain = |text: Text| self.text(text).into_owned();
        match step {
            StepKind::ReviewDossier(count) => n(Text::StepReviewDossier, count),
            StepKind::CutHighlight => plain(Text::StepCutHighlight),
            StepKind::ConfirmBrief => plain(Text::StepConfirmBrief),
            StepKind::DecideClaims(count) => n(Text::StepDecideClaims, count),
            StepKind::CompleteBrief => plain(Text::StepCompleteBrief),
            StepKind::WriteScript => plain(Text::StepWriteScript),
            StepKind::ReviewScript => plain(Text::StepReviewScript),
            StepKind::RewriteScript => plain(Text::StepRewriteScript),
            StepKind::RecordNarration => plain(Text::StepRecordNarration),
            StepKind::RecordAgain => plain(Text::StepRecordAgain),
            StepKind::FixTakes(count) => n(Text::StepFixTakes, count),
            StepKind::PlanScenes => plain(Text::StepPlanScenes),
            StepKind::PlaceScenes => plain(Text::StepPlaceScenes),
            StepKind::PlanAgain => plain(Text::StepPlanAgain),
            StepKind::WriteCustomScenes(count) => n(Text::StepWriteCustomScenes, count),
            StepKind::CheckWords(count) => n(Text::StepCheckWords, count),
            StepKind::FilmScenes(count) => n(Text::StepFilmScenes, count),
            StepKind::SetUpThreeD(count) => n(Text::StepSetUpThreeD, count),
            StepKind::DrawThreeD(count) => n(Text::StepDrawThreeD, count),
            StepKind::ReviewImages(count) => n(Text::StepReviewImages, count),
            StepKind::DrawImages(count) => n(Text::StepDrawImages, count),
            StepKind::ReviewClips(count) => n(Text::StepReviewClips, count),
            StepKind::AnimateClips(count) => n(Text::StepAnimateClips, count),
            StepKind::BuildCut => plain(Text::StepBuildCut),
            StepKind::Render => plain(Text::StepRender),
            StepKind::RenderAgain => plain(Text::StepRenderAgain),
            StepKind::ResumeRender => plain(Text::StepResumeRender),
            StepKind::Export => plain(Text::StepExport),
            StepKind::ExportAgain => plain(Text::StepExportAgain),
            StepKind::ExportRest => plain(Text::StepExportRest),
            StepKind::ResumeExport => plain(Text::StepResumeExport),
            StepKind::Post => plain(Text::StepPost),
        }
    }

    /// A video's stages and what generating its next steps would cost;
    /// `None` when a view does not load.
    pub(crate) fn stages_of(
        &self,
        video: VideoProjectId,
    ) -> Option<(Vec<StageStatus>, StepEstimates)> {
        let project = self.themes.project(video).ok().flatten()?;
        if let Some(standing) = self.highlight_standing(&project).ok()? {
            let renders = self.render_summary(video).ok()?;
            let exports = self.export_summary(video).ok()?;
            let stages = highlight_stages(standing, &renders, &exports);
            return Some((stages, StepEstimates::default()));
        }
        let script = self.script(video).ok()?;
        let narration = self.narration(video).ok()?;
        let scenes = self.scenes(video).ok()?;
        let renders = self.render_summary(video).ok()?;
        let exports = self.export_summary(video).ok()?;
        let stages = project_stages(&script, &narration, &scenes, &renders, &exports);
        let estimates = StepEstimates {
            script: Some(script.estimate.clone()),
            narration: narration.estimate.clone(),
            plan: scenes.plan_estimate.clone(),
            custom: (scenes.plan.as_ref())
                .and_then(|plan| self.every_writing_estimate(plan).ok().flatten()),
            images: scenes.images_estimate.clone(),
            clips: scenes.clips.missing_estimate.clone(),
            clip_finals: scenes.clips.missing_finals.clone(),
        };
        Some((stages, estimates))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(stage: Stage, state: StageState, note: StageNote) -> StageStatus {
        StageStatus { stage, state, note }
    }

    fn done(stage: Stage) -> StageStatus {
        status(stage, StageState::Done, StageNote::Working)
    }

    fn locked(stage: Stage, after: Stage) -> StageStatus {
        status(stage, StageState::Locked, StageNote::After(after))
    }

    /// A video at its very start: a script to write, the rest locked.
    fn fresh() -> Vec<StageStatus> {
        vec![
            status(Stage::Script, StageState::Open, StageNote::ScriptMissing),
            locked(Stage::Narration, Stage::Script),
            locked(Stage::Scenes, Stage::Narration),
            locked(Stage::Clips, Stage::Scenes),
            locked(Stage::Edit, Stage::Scenes),
            locked(Stage::Render, Stage::Edit),
            locked(Stage::Publish, Stage::Render),
        ]
    }

    /// Every stage done, with `last` in place of the stage it names.
    fn all_done_but(last: StageStatus) -> Vec<StageStatus> {
        [
            Stage::Script,
            Stage::Narration,
            Stage::Scenes,
            Stage::Clips,
            Stage::Edit,
            Stage::Render,
            Stage::Publish,
        ]
        .into_iter()
        .map(|stage| {
            if stage == last.stage {
                last
            } else if stage == Stage::Edit {
                status(Stage::Edit, StageState::Open, StageNote::EditorReady)
            } else {
                done(stage)
            }
        })
        .collect()
    }

    /// `stages` with the cut built but not rendered yet.
    fn unrendered(mut stages: Vec<StageStatus>) -> Vec<StageStatus> {
        for status in &mut stages {
            if status.stage == Stage::Render {
                *status = StageStatus {
                    stage: Stage::Render,
                    state: StageState::Open,
                    note: StageNote::RenderReady,
                };
            }
        }
        stages
    }

    fn step(stages: &[StageStatus]) -> NextStep {
        next_step(stages, Posts::default(), &StepEstimates::default())
    }

    fn doing(stage: Stage, step: StepKind) -> NextStep {
        NextStep::Do(NextAction {
            stage,
            step,
            estimate: None,
            finals: None,
        })
    }

    fn priced(cents: u64) -> SpendEstimate {
        SpendEstimate {
            providers: vec![crate::ProviderEstimate {
                provider: bardo_domain::Provider::Claude,
                amount: Some(Money::from_cents(cents)),
                spent: Money::default(),
                budget: None,
                level: None,
                paid_by: bardo_domain::KeyPayer::App,
                at_most: false,
            }],
            ..SpendEstimate::default()
        }
    }

    #[test]
    fn a_new_video_writes_its_script_with_the_scripts_estimate() {
        let estimates = StepEstimates {
            script: Some(priced(3)),
            ..StepEstimates::default()
        };
        assert_eq!(
            next_step(&fresh(), Posts::default(), &estimates),
            NextStep::Do(NextAction {
                stage: Stage::Script,
                step: StepKind::WriteScript,
                estimate: Some(priced(3)),
                finals: None,
            })
        );
    }

    #[test]
    fn an_ad_starts_by_confirming_its_brief() {
        let mut stages = fresh();
        stages[0] = locked(Stage::Script, Stage::Brief);
        stages.insert(
            0,
            status(Stage::Brief, StageState::Open, StageNote::BriefToConfirm),
        );
        assert_eq!(step(&stages), doing(Stage::Brief, StepKind::ConfirmBrief));
        stages[0] = status(
            Stage::Brief,
            StageState::Attention,
            StageNote::BriefClaimsChanged(2),
        );
        assert_eq!(
            step(&stages),
            doing(Stage::Brief, StepKind::DecideClaims(2))
        );
    }

    #[test]
    fn a_script_to_review_comes_before_anything_later() {
        let mut stages = fresh();
        stages[0] = status(
            Stage::Script,
            StageState::Attention,
            StageNote::ScriptToReview,
        );
        stages[1] = status(
            Stage::Narration,
            StageState::Open,
            StageNote::NarrationMissing,
        );
        assert_eq!(step(&stages), doing(Stage::Script, StepKind::ReviewScript));
    }

    #[test]
    fn the_narration_is_recorded_then_recorded_again_when_stale() {
        let estimates = StepEstimates {
            narration: Some(priced(40)),
            ..StepEstimates::default()
        };
        let mut stages = fresh();
        stages[0] = done(Stage::Script);
        stages[1] = status(
            Stage::Narration,
            StageState::Open,
            StageNote::NarrationMissing,
        );
        assert_eq!(
            next_step(&stages, Posts::default(), &estimates),
            NextStep::Do(NextAction {
                stage: Stage::Narration,
                step: StepKind::RecordNarration,
                estimate: Some(priced(40)),
                finals: None,
            })
        );
        stages[1] = status(
            Stage::Narration,
            StageState::Attention,
            StageNote::NarrationStale,
        );
        assert_eq!(
            step(&stages),
            doing(Stage::Narration, StepKind::RecordAgain)
        );
    }

    #[test]
    fn a_capture_with_takes_to_fix_asks_for_them() {
        let mut stages = all_done_but(done(Stage::Script));
        stages.insert(
            2,
            status(
                Stage::Capture,
                StageState::Attention,
                StageNote::TakesFlagged(3),
            ),
        );
        assert_eq!(step(&stages), doing(Stage::Capture, StepKind::FixTakes(3)));
    }

    #[test]
    fn scenes_are_planned_placed_reviewed_and_drawn() {
        let estimates = StepEstimates {
            plan: Some(priced(5)),
            images: Some(priced(80)),
            ..StepEstimates::default()
        };
        let at = |state, note| {
            next_step(
                &unrendered(all_done_but(status(Stage::Scenes, state, note))),
                Posts::default(),
                &estimates,
            )
        };
        assert_eq!(
            at(StageState::Open, StageNote::ScenesMissing),
            NextStep::Do(NextAction {
                stage: Stage::Scenes,
                step: StepKind::PlanScenes,
                estimate: Some(priced(5)),
                finals: None,
            })
        );
        assert_eq!(
            at(StageState::Attention, StageNote::ScenesToPlace),
            doing(Stage::Scenes, StepKind::PlaceScenes)
        );
        assert_eq!(
            at(StageState::Attention, StageNote::ImagesToReview(2)),
            doing(Stage::Scenes, StepKind::ReviewImages(2))
        );
        assert_eq!(
            at(StageState::Partial, StageNote::Images { done: 4, total: 9 }),
            NextStep::Do(NextAction {
                stage: Stage::Scenes,
                step: StepKind::DrawImages(5),
                estimate: Some(priced(80)),
                finals: None,
            })
        );
    }

    #[test]
    fn gaps_left_in_images_or_clips_wait_no_longer_once_the_video_is_rendered() {
        // Built with stills where clips are missing, then rendered: the
        // video is ready to post, not waiting on paid gap filling.
        let mut stages = all_done_but(status(
            Stage::Clips,
            StageState::Partial,
            StageNote::Clips { done: 5, total: 8 },
        ));
        stages[2] = status(
            Stage::Scenes,
            StageState::Partial,
            StageNote::Images { done: 6, total: 8 },
        );
        assert_eq!(step(&stages), doing(Stage::Publish, StepKind::Post));

        // Before any render, the gaps are still the next thing to do.
        let stages = unrendered(stages);
        assert_eq!(step(&stages), doing(Stage::Scenes, StepKind::DrawImages(2)));

        // Clips to review still ask for a decision after a render.
        let mut stages = all_done_but(status(
            Stage::Clips,
            StageState::Attention,
            StageNote::ClipsToReview(2),
        ));
        stages[2] = done(Stage::Scenes);
        assert_eq!(step(&stages), doing(Stage::Clips, StepKind::ReviewClips(2)));
    }

    #[test]
    fn clips_left_to_animate_carry_their_estimate() {
        let estimates = StepEstimates {
            clips: Some(priced(140)),
            ..StepEstimates::default()
        };
        let stages = unrendered(all_done_but(status(
            Stage::Clips,
            StageState::Partial,
            StageNote::Clips { done: 7, total: 14 },
        )));
        assert_eq!(
            next_step(&stages, Posts::default(), &estimates),
            NextStep::Do(NextAction {
                stage: Stage::Clips,
                step: StepKind::AnimateClips(7),
                estimate: Some(priced(140)),
                finals: None,
            })
        );
        let review = all_done_but(status(
            Stage::Clips,
            StageState::Attention,
            StageNote::ClipsToReview(1),
        ));
        assert_eq!(step(&review), doing(Stage::Clips, StepKind::ReviewClips(1)));
    }

    #[test]
    fn without_a_cut_the_editor_is_the_step() {
        let stages = all_done_but(locked(Stage::Render, Stage::Edit));
        assert_eq!(step(&stages), doing(Stage::Edit, StepKind::BuildCut));
    }

    #[test]
    fn a_cut_is_rendered_again_when_it_changed_or_resumed_when_it_stopped() {
        let at = |state, note| step(&all_done_but(status(Stage::Render, state, note)));
        assert_eq!(
            at(StageState::Open, StageNote::RenderReady),
            doing(Stage::Render, StepKind::Render)
        );
        assert_eq!(
            at(StageState::Attention, StageNote::RenderOutdated(1)),
            doing(Stage::Render, StepKind::RenderAgain)
        );
        assert_eq!(
            at(StageState::Attention, StageNote::FileGone(1)),
            doing(Stage::Render, StepKind::RenderAgain)
        );
        assert_eq!(
            at(StageState::Attention, StageNote::RenderStopped),
            doing(Stage::Render, StepKind::ResumeRender)
        );
        assert_eq!(
            at(StageState::Working, StageNote::Rendering),
            NextStep::Working(Stage::Render)
        );
    }

    #[test]
    fn a_render_is_exported_then_posted() {
        let at = |state, note| step(&all_done_but(status(Stage::Publish, state, note)));
        assert_eq!(
            at(StageState::Open, StageNote::ExportReady),
            doing(Stage::Publish, StepKind::Export)
        );
        assert_eq!(
            at(StageState::Partial, StageNote::Exported(1)),
            doing(Stage::Publish, StepKind::ExportRest)
        );
        assert_eq!(
            at(StageState::Attention, StageNote::ExportOutdated(2)),
            doing(Stage::Publish, StepKind::ExportAgain)
        );
        assert_eq!(
            at(StageState::Attention, StageNote::ExportStopped),
            doing(Stage::Publish, StepKind::ResumeExport)
        );
        assert_eq!(
            at(StageState::Done, StageNote::Exported(2)),
            doing(Stage::Publish, StepKind::Post)
        );
    }

    #[test]
    fn a_stage_at_work_holds_the_video_until_it_ends() {
        let mut stages = fresh();
        stages[0] = status(Stage::Script, StageState::Working, StageNote::Working);
        assert_eq!(step(&stages), NextStep::Working(Stage::Script));
    }

    #[test]
    fn a_video_waiting_on_a_publication_has_nothing_to_do() {
        let at = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1000);
        let stages = all_done_but(done(Stage::Publish));
        let waiting = Posts {
            waiting: Some(Some(at)),
            ..Posts::default()
        };
        assert_eq!(
            next_step(&stages, waiting, &StepEstimates::default()),
            NextStep::WaitingOnPost { at: Some(at) }
        );
        let sending = Posts {
            sending: true,
            ..Posts::default()
        };
        assert_eq!(
            next_step(&stages, sending, &StepEstimates::default()),
            NextStep::Working(Stage::Publish)
        );
        let posted = Posts {
            posted: true,
            ..Posts::default()
        };
        assert_eq!(
            next_step(&stages, posted, &StepEstimates::default()),
            NextStep::Finished
        );
        assert!(!NextStep::Finished.in_progress());
        // What the list of videos asks without reading the stages (#901).
        let another_on_its_way = Posts {
            posted: true,
            ..sending
        };
        for posts in [waiting, sending, posted, another_on_its_way] {
            let next = next_step(&stages, posts, &StepEstimates::default());
            assert_eq!(posts.finished(), next == NextStep::Finished, "{posts:?}");
        }
        assert!(posted.finished() && !Posts::default().finished());
    }

    /// Issue #640: a video's posts say when the first of them went up;
    /// an upload still on its way is no post yet.
    #[test]
    fn posts_say_when_the_first_of_them_went_up() {
        use bardo_domain::{
            Network, NetworkAccountId, PostLink, ProfileId, PublicationId, PublicationKind,
            RenderId,
        };
        let at = |secs| SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs);
        let manual = |posted_at| Publication {
            id: PublicationId::new(),
            owner: ProfileId::new(),
            project: VideoProjectId::new(),
            account: NetworkAccountId::new(),
            network: Network::YouTube,
            render: RenderId::new(),
            link: Some(PostLink::parse(Network::YouTube, "https://youtu.be/dQw4w9WgXcQ").unwrap()),
            kind: PublicationKind::Manual,
            posted_at,
            linked_at: posted_at,
            checked_at: None,
            missing_since: None,
            insights_id: None,
        };
        assert_eq!(Posts::of(&[]).since, None);
        let posts = Posts::of(&[manual(at(2_000)), manual(at(1_000))]);
        assert!(posts.posted);
        assert_eq!(posts.since, Some(at(1_000)));
    }
    mod with_a_project {
        use std::sync::Arc;

        use bardo_domain::{ChannelDraft, Niche, Theme, ThemeIdea, ThemeRepository};
        use bardo_storage::Database;

        use super::*;
        use crate::{Repositories, testing};

        fn app() -> (Bardo, Arc<Database>) {
            let db = Arc::new(Database::open_in_memory().unwrap());
            let repositories = Repositories::shared(
                Arc::clone(&db),
                Arc::new(bardo_storage::MemorySecretStore::default()),
            );
            let app = Bardo::start(repositories, testing::providers(), Some("en-US")).unwrap();
            (app, db)
        }

        fn theme(app: &Bardo, channel: ChannelId, title: &str) -> Theme {
            let theme = Theme::suggested(
                app.profile().id,
                channel,
                Niche::new("space history").unwrap(),
                ThemeIdea::new(title, "The last signal.").unwrap(),
                SystemTime::now(),
                0,
                None,
            );
            app.themes
                .save_themes(std::slice::from_ref(&theme))
                .unwrap();
            theme
        }

        #[test]
        fn a_new_project_shows_nothing_and_a_started_video_its_first_step() {
            let (app, db) = app();
            let empty = app.overview().unwrap();
            assert!(empty.videos.is_empty() && empty.channels.is_empty());

            let space = app
                .create_channel(ChannelDraft {
                    name: "Space Archives".into(),
                    ..ChannelDraft::default()
                })
                .unwrap();
            let mut approved = theme(&app, space.id, "Apollo");
            theme(&app, space.id, "Voyager");
            let video = approved.approve(SystemTime::now()).unwrap();
            app.themes.start_project(&approved, &video).unwrap();

            use bardo_domain::CostRepository;
            db.record_cost(&bardo_domain::CostRecord {
                id: bardo_domain::CostRecordId::new(),
                owner: app.profile().id,
                provider: bardo_domain::Provider::Claude,
                model: "claude".into(),
                purpose: bardo_domain::CostPurpose::Script,
                usage: bardo_domain::Metered::default(),
                cost: bardo_domain::Cost::Estimated(Money::from_cents(250)),
                channel: Some(space.id),
                project: Some(video.id),
                job: None,
                at: SystemTime::now(),
                origin: bardo_domain::WorkOrigin::default(),
                paid_by: bardo_domain::KeyPayer::App,
            })
            .unwrap();

            let view = app.overview().unwrap();
            assert_eq!(view.channels.len(), 1);
            assert_eq!(view.spent, Money::from_cents(250));
            assert_eq!(
                view.ideas,
                IdeasWaiting {
                    unranked: 1,
                    ..IdeasWaiting::default()
                }
            );
            let [shown] = view.videos.as_slice() else {
                panic!("one video in progress: {:?}", view.videos);
            };
            assert_eq!(shown.title, "Apollo");
            assert_eq!(shown.channel_name, "Space Archives");
            let NextStep::Do(action) = &shown.next else {
                panic!("a step to do: {:?}", shown.next);
            };
            assert_eq!(
                (action.stage, action.step),
                (Stage::Script, StepKind::WriteScript)
            );
            assert_eq!(shown.status.map(|status| status.stage), Some(Stage::Script));
            assert!(
                app.next_step_text(&shown.next)
                    .starts_with("Next step: write the script"),
                "{}",
                app.next_step_text(&shown.next)
            );

            // Another project shows none of it.
            app.create_project(bardo_domain::ProjectDraft {
                name: "Cooking".into(),
                ..Default::default()
            })
            .unwrap();
            let other = app.overview().unwrap();
            assert!(other.videos.is_empty() && other.ideas.is_empty());
            assert_eq!(other.spent, Money::default());
        }

        #[test]
        fn the_navigation_counts_what_the_overview_lists() {
            let (app, _db) = app();
            assert_eq!(app.nav_counts().unwrap(), NavCounts::default());

            let space = app
                .create_channel(ChannelDraft {
                    name: "Space Archives".into(),
                    niche: "space history".into(),
                    ..ChannelDraft::default()
                })
                .unwrap();
            // Two videos in progress, two themes waiting and one approved
            // whose video never started.
            start(&app, space.id, "Apollo", 10);
            let archived = start(&app, space.id, "Gemini", 20);
            start(&app, space.id, "Skylab", 30);
            theme(&app, space.id, "Voyager");
            theme(&app, space.id, "Pioneer");
            let mut orphan = theme(&app, space.id, "Mariner");
            orphan.approve(SystemTime::now()).unwrap();
            app.themes
                .save_themes(std::slice::from_ref(&orphan))
                .unwrap();
            app.archive_video(archived).unwrap();

            let view = app.overview().unwrap();
            let counts = app.nav_counts().unwrap();
            assert_eq!(counts.videos, view.videos.len());
            assert_eq!(counts.ideas, view.ideas.total());
            assert_eq!(
                counts,
                NavCounts {
                    ideas: 3,
                    videos: 2
                }
            );
            assert_eq!(view.ideas.total(), 3);
            assert!(!view.ideas.is_empty());

            // Themes can show them there, whatever it showed before.
            let there = Some((space.id, "space history".to_owned()));
            assert_eq!(app.where_ideas_wait(None).unwrap(), there);
            let other = app
                .create_channel(ChannelDraft {
                    name: "Sea Archives".into(),
                    niche: "space history".into(),
                    ..ChannelDraft::default()
                })
                .unwrap();
            let shown = Some((other.id, "space history"));
            assert_eq!(app.where_ideas_wait(shown).unwrap(), there);
            // The one on screen first, once it has one.
            theme(&app, other.id, "Nautilus");
            let found = app.where_ideas_wait(shown).unwrap();
            assert_eq!(found.map(|(channel, _)| channel), Some(other.id));

            // Another project counts its own, which is nothing yet.
            app.create_project(bardo_domain::ProjectDraft {
                name: "Cooking".into(),
                ..Default::default()
            })
            .unwrap();
            assert_eq!(app.nav_counts().unwrap(), NavCounts::default());
        }

        /// A video in progress, started at `secs`.
        fn start(app: &Bardo, channel: ChannelId, title: &str, secs: u64) -> VideoProjectId {
            let at = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs);
            let mut approved = theme(app, channel, title);
            let video = approved.approve(at).unwrap();
            app.themes.start_project(&approved, &video).unwrap();
            video.id
        }

        #[test]
        fn several_videos_in_progress_give_the_screen_one_primary_action() {
            let (app, _) = app();
            let space = app
                .create_channel(ChannelDraft {
                    name: "Space Archives".into(),
                    ..ChannelDraft::default()
                })
                .unwrap();
            let apollo = start(&app, space.id, "Apollo", 1_700_000_000);
            let voyager = start(&app, space.id, "Voyager", 1_700_000_100);
            let gemini = start(&app, space.id, "Gemini", 1_700_000_200);

            // Each has a step to do, and only one may lead the screen:
            // the newest while none was opened.
            let view = app.overview().unwrap();
            assert_eq!(view.videos.len(), 3);
            assert!(
                view.videos
                    .iter()
                    .all(|video| matches!(video.next, NextStep::Do(_)))
            );
            let leading = |view: &OverviewView| -> Vec<VideoProjectId> {
                view.videos
                    .iter()
                    .filter(|video| view.step_rank(video.id) != StepRank::Quiet)
                    .map(|video| video.id)
                    .collect()
            };
            assert_eq!(leading(&view), [gemini]);
            assert_eq!(view.step_rank(gemini), StepRank::Leads(Lead::NextStep));
            assert_eq!(view.featured().map(|video| video.id), Some(gemini));
            assert_eq!(
                view.others().map(|video| video.id).collect::<Vec<_>>(),
                [voyager, apollo]
            );

            // The video the user opened last takes its place, and the
            // others stay listed newest first.
            app.video_opened(apollo);
            let view = app.overview().unwrap();
            assert_eq!(leading(&view), [apollo]);
            assert_eq!(
                view.others().map(|video| video.id).collect::<Vec<_>>(),
                [gemini, voyager]
            );
        }

        /// Issue #404: the start screen. The last video open is the one
        /// opened last, never one only created; the Overview's choice, or
        /// no video opened yet, opens on the Overview.
        #[test]
        fn bardo_opens_on_the_last_video_open_only_when_asked_to() {
            let (mut app, _) = app();
            let space = app
                .create_channel(ChannelDraft {
                    name: "Space Archives".into(),
                    ..ChannelDraft::default()
                })
                .unwrap();
            let apollo = start(&app, space.id, "Apollo", 10);
            let voyager = start(&app, space.id, "Voyager", 20);
            app.video_opened(apollo);
            assert_eq!(app.start_video(), None, "the Overview is the default");
            app.set_start_screen(bardo_domain::StartScreen::LastVideo)
                .unwrap();
            assert_eq!(app.start_video(), Some(apollo));
            app.video_opened(voyager);
            assert_eq!(app.start_video(), Some(voyager));

            // In another project, where that video is not listed, Bardo
            // opens on the Overview.
            app.create_project(bardo_domain::ProjectDraft {
                name: "Cooking".into(),
                ..Default::default()
            })
            .unwrap();
            assert_eq!(app.start_video(), None);
        }

        /// Issue #871: Channels opens on the channel worked on last.
        #[test]
        fn the_channel_used_last_is_the_one_of_the_video_opened_last() {
            let (app, _) = app();
            assert_eq!(app.channel_used_last(), None);
            let channel = |name: &str| {
                let draft = ChannelDraft {
                    name: name.into(),
                    ..ChannelDraft::default()
                };
                app.create_channel(draft).unwrap().id
            };
            let (space, deep) = (channel("Space Archives"), channel("Abyss"));
            assert_eq!(app.channel_used_last(), Some(deep), "the first by name");
            let apollo = start(&app, space, "Apollo", 10);
            assert_eq!(app.channel_used_last(), Some(space));
            let squid = start(&app, deep, "Squid", 20);
            assert_eq!(app.channel_used_last(), Some(deep), "the newest video");
            // Opened at times of their own: two openings in one millisecond
            // tie.
            let opened = |video, secs| {
                let at = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs);
                app.themes.project_opened(video, at).unwrap();
            };
            opened(apollo, 30);
            assert_eq!(app.channel_used_last(), Some(space));
            opened(squid, 40);
            assert_eq!(app.channel_used_last(), Some(deep));

            // Another project has channels of its own.
            app.create_project(bardo_domain::ProjectDraft {
                name: "Cooking".into(),
                ..Default::default()
            })
            .unwrap();
            assert_eq!(app.channel_used_last(), None);
        }

        #[test]
        fn a_profile_that_opened_no_video_starts_on_the_overview() {
            let (mut app, _) = app();
            let space = app
                .create_channel(ChannelDraft {
                    name: "Space Archives".into(),
                    ..ChannelDraft::default()
                })
                .unwrap();
            start(&app, space.id, "Apollo", 10);
            app.set_start_screen(bardo_domain::StartScreen::LastVideo)
                .unwrap();
            assert_eq!(app.start_video(), None);
        }

        #[test]
        fn the_video_list_shows_every_video_of_the_project_newest_first() {
            let (app, _) = app();
            let space = app
                .create_channel(ChannelDraft {
                    name: "Space Archives".into(),
                    ..ChannelDraft::default()
                })
                .unwrap();
            let sea = app
                .create_channel(ChannelDraft {
                    name: "Sea Voices".into(),
                    ..ChannelDraft::default()
                })
                .unwrap();
            let apollo = start(&app, space.id, "Apollo", 1_700_000_000);
            let kraken = start(&app, sea.id, "Kraken", 1_700_000_100);
            let gemini = start(&app, space.id, "Gemini", 1_700_000_200);

            let list = app.video_list(false).unwrap();
            assert_eq!(
                list.iter().map(|video| video.id).collect::<Vec<_>>(),
                [gemini, kraken, apollo]
            );
            let shown = &list[1];
            assert_eq!(shown.channel, Some(sea.id));
            assert_eq!(shown.channel_name.as_deref(), Some("Sea Voices"));
            assert_eq!(shown.picture, None, "nothing drawn yet");
            let progress = app.video_progress(kraken).unwrap();
            assert!(!progress.stages.is_empty());
            assert_eq!(
                progress.status.map(|status| status.stage),
                Some(Stage::Script)
            );
            assert!(matches!(progress.next, NextStep::Do(_)));
            assert_eq!(app.video_progress(VideoProjectId::new()), None);
            assert!(app.video_list(true).unwrap().is_empty());

            // An archived video is listed with the archived ones alone.
            app.archive_video(kraken).unwrap();
            assert_eq!(
                app.video_list(false)
                    .unwrap()
                    .iter()
                    .map(|video| video.id)
                    .collect::<Vec<_>>(),
                [gemini, apollo]
            );
            assert_eq!(
                app.video_list(true)
                    .unwrap()
                    .iter()
                    .map(|video| video.id)
                    .collect::<Vec<_>>(),
                [kraken]
            );
        }

        /// Issue #640: a video in progress shows its stages as a line,
        /// its stage in words and its step, alone where a heading says
        /// *Next step*; a posted one shows no line and no step, only that
        /// it is posted and the day its first post went up.
        #[test]
        fn a_posted_video_shows_no_stages_only_that_it_is_posted_and_when() {
            let (app, _) = app();
            let space = app
                .create_channel(ChannelDraft {
                    name: "Space Archives".into(),
                    ..ChannelDraft::default()
                })
                .unwrap();
            let apollo = start(&app, space.id, "Apollo", 1_700_000_000);
            let progress = app.video_progress(apollo).unwrap();
            assert_eq!(progress.posted_at, None);
            let standing = app.video_standing(&progress);
            assert!(standing.line);
            assert_eq!(standing.state.as_deref(), Some("Script: Not written yet"));
            assert_eq!(standing.since, None);
            assert_eq!(
                standing.waiting.as_deref(),
                Some("Next step: write the script")
            );
            assert_eq!(standing.step.as_deref(), Some("Write the script"));

            // Noon UTC on October 4, 2026: the same day in every zone a
            // test runs in.
            let noon = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_791_115_200);
            let posted = VideoProgress {
                status: None,
                next: NextStep::Finished,
                posted_at: Some(noon),
                ..progress.clone()
            };
            assert_eq!(
                app.video_standing(&posted),
                VideoStanding {
                    line: false,
                    state: Some("Posted".into()),
                    since: Some("October 4, 2026".into()),
                    waiting: None,
                    step: None,
                }
            );
            // A post whose day is not known says it is posted, no more.
            let undated = VideoProgress {
                posted_at: None,
                ..posted
            };
            assert_eq!(app.video_standing(&undated).since, None);

            // A video that waits on its post has no stage to say: why
            // nothing is to do stands in both wordings.
            let waiting = VideoProgress {
                status: None,
                next: NextStep::WaitingOnPost { at: None },
                ..progress
            };
            let standing = app.video_standing(&waiting);
            assert!(standing.line);
            assert_eq!(standing.state, None);
            assert_eq!(standing.step, standing.waiting);
            assert_eq!(
                standing.step.as_deref(),
                Some("Nothing to do until the post goes out.")
            );
        }

        /// A list of 200 videos is read at once and without a picture's
        /// file being touched: each row carries its picture's path, the
        /// cache is asked nothing until a background worker asks it, and
        /// no stage is read before the list shows (#400).
        #[test]
        fn two_hundred_videos_are_listed_without_reading_a_picture() {
            struct Untouched;
            impl bardo_domain::Miniatures for Untouched {
                fn frame(
                    &self,
                    _: bardo_domain::MiniatureShelf,
                    _: &std::path::Path,
                    _: Option<std::time::Duration>,
                    _: bardo_domain::MiniatureMaker<'_>,
                ) -> Option<std::path::PathBuf> {
                    panic!("listing videos asked the cache for a miniature");
                }
                fn forget(&self, _: bardo_domain::MiniatureShelf) {}
                fn sweep(&self) {}
            }
            let db = Arc::new(Database::open_in_memory().unwrap());
            let repositories = Repositories {
                miniatures: Arc::new(Untouched),
                ..Repositories::shared(
                    Arc::clone(&db),
                    Arc::new(bardo_storage::MemorySecretStore::default()),
                )
            };
            let app = Bardo::start(repositories, testing::providers(), Some("en-US")).unwrap();
            let space = app
                .create_channel(ChannelDraft {
                    name: "Space Archives".into(),
                    ..ChannelDraft::default()
                })
                .unwrap();
            for n in 0..200 {
                start(&app, space.id, &format!("Video {n}"), 1_700_000_000 + n);
            }
            let began = std::time::Instant::now();
            let list = app.video_list(false).unwrap();
            let took = began.elapsed();
            assert_eq!(list.len(), 200);
            assert_eq!(list[0].title, "Video 199");
            // Generous for a debug build on a busy runner: reading every
            // video's stages here took over 20 s.
            assert!(
                took < std::time::Duration::from_secs(3),
                "listing 200 videos took {took:?}"
            );
        }

        #[test]
        fn a_featured_video_with_nothing_to_do_leaves_the_screen_without_a_primary_action() {
            let view = OverviewView {
                videos: vec![VideoInProgress {
                    id: VideoProjectId::new(),
                    title: "Apollo".into(),
                    channel: ChannelId::new(),
                    channel_name: "Space Archives".into(),
                    format: VideoFormat::Short,
                    is_ad: false,
                    is_highlight: false,
                    stages: Vec::new(),
                    status: None,
                    next: NextStep::Working(Stage::Scenes),
                    picture: None,
                    created_at: SystemTime::UNIX_EPOCH,
                    touched_at: SystemTime::UNIX_EPOCH,
                }],
                alike: Vec::new(),
                ideas: IdeasWaiting::default(),
                channels: Vec::new(),
                spent: Money::default(),
                closest_budget: None,
                narrators: Vec::new(),
            };
            let video = view.videos[0].id;
            assert_eq!(view.featured().map(|video| video.id), Some(video));
            assert_eq!(view.step_rank(video), StepRank::Quiet);
        }
    }
}
