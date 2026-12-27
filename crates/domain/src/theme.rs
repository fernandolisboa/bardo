//! Themes (CONTEXT.md): specific video ideas inside a niche. Claude
//! proposes them, the decision engine ranks them with typed reasons, and
//! the user edits, discards or approves each one. Approving starts a video
//! project (PRD stories 25-28).

use std::fmt;
use std::sync::Arc;
use std::time::SystemTime;

use crate::{
    ChannelId, Confidence, HookModel, JobId, Money, Niche, PerformanceReason, PersonaId, ProductId,
    ProductionMode, ProfileId, RepositoryError, Score, StyleChoice, VideoFormat, VideoLength,
    VideoSettings,
};

uuid_id!(
    /// Identifies a theme.
    ThemeId
);
uuid_id!(
    /// Identifies a video project.
    VideoProjectId
);

/// Why typed theme text is not valid. One entry per problem, so a form can
/// show them all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeFieldError {
    TitleRequired,
    TitleTooLong,
    AngleTooLong,
    FirstLineTooLong,
}

impl ThemeFieldError {
    pub const ALL: [ThemeFieldError; 4] = [
        ThemeFieldError::TitleRequired,
        ThemeFieldError::TitleTooLong,
        ThemeFieldError::AngleTooLong,
        ThemeFieldError::FirstLineTooLong,
    ];
}

/// The idea itself: a working title, the angle the video takes and, when
/// it has one, the first line of its narration (#859). Always valid: title
/// present, all trimmed and within limits, the first line on one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeIdea {
    title: String,
    angle: String,
    first_line: String,
}

impl ThemeIdea {
    /// Limits are in characters, not bytes, so accents count once.
    pub const MAX_TITLE_CHARS: usize = 120;
    pub const MAX_ANGLE_CHARS: usize = 500;
    pub const MAX_FIRST_LINE_CHARS: usize = 200;

    /// An idea with no first line.
    pub fn new(title: &str, angle: &str) -> Result<Self, Vec<ThemeFieldError>> {
        Self::opening_with(title, angle, "")
    }

    /// An idea whose video opens with `first_line`; blank for none.
    pub fn opening_with(
        title: &str,
        angle: &str,
        first_line: &str,
    ) -> Result<Self, Vec<ThemeFieldError>> {
        let title = title.trim();
        let angle = angle.trim();
        let first_line = first_line.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut errors = Vec::new();
        if title.is_empty() {
            errors.push(ThemeFieldError::TitleRequired);
        } else if title.chars().count() > Self::MAX_TITLE_CHARS {
            errors.push(ThemeFieldError::TitleTooLong);
        }
        if angle.chars().count() > Self::MAX_ANGLE_CHARS {
            errors.push(ThemeFieldError::AngleTooLong);
        }
        if first_line.chars().count() > Self::MAX_FIRST_LINE_CHARS {
            errors.push(ThemeFieldError::FirstLineTooLong);
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(Self {
            title: title.to_owned(),
            angle: angle.to_owned(),
            first_line,
        })
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    /// What the video covers and why it hooks; may be empty.
    pub fn angle(&self) -> &str {
        &self.angle
    }

    /// The first words the narrator says; `None` for an idea that has
    /// none, as every idea from before #859.
    pub fn first_line(&self) -> Option<&str> {
        (!self.first_line.is_empty()).then_some(self.first_line.as_str())
    }

    /// Whether two ideas would read as the same title to the user.
    pub fn same_title(&self, other: &str) -> bool {
        normalized(&self.title) == normalized(other)
    }
}

fn normalized(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Where a theme is in the user's review.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeStatus {
    /// Proposed, waiting for the user.
    Suggested,
    /// The user started a video project from it.
    Approved,
    /// The user set it aside.
    Discarded,
}

impl ThemeStatus {
    pub const ALL: [ThemeStatus; 3] = [
        ThemeStatus::Suggested,
        ThemeStatus::Approved,
        ThemeStatus::Discarded,
    ];

    /// Stable name stored in the database.
    pub fn code(self) -> &'static str {
        match self {
            ThemeStatus::Suggested => "suggested",
            ThemeStatus::Approved => "approved",
            ThemeStatus::Discarded => "discarded",
        }
    }
}

impl fmt::Display for ThemeStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown theme status: {0}")]
pub struct UnknownThemeStatus(pub String);

impl std::str::FromStr for ThemeStatus {
    type Err = UnknownThemeStatus;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        ThemeStatus::ALL
            .into_iter()
            .find(|status| status.code() == s)
            .ok_or_else(|| UnknownThemeStatus(s.to_owned()))
    }
}

/// One typed reason behind a ranking: the engine's 0–100 score on one
/// question and how sure it was.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reason {
    pub score: Score,
    pub confidence: Confidence,
}

/// What the decision engine said about a theme. Whether it holds a viewer
/// is judged from its first line, when it has one; competition and trend
/// for the theme's own angle, with the niche's research numbers as
/// context; fit against the channel, and past performance against the
/// channel's own published videos, when it has some.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeRanking {
    /// Whether its first line would hold a viewer of the channel (#859).
    /// Higher is better. `None` for an idea with no first line.
    pub hook: Option<Reason>,
    /// How well the idea fits the channel. Higher is better.
    pub fit: Reason,
    /// Viewer demand for the idea right now. Higher is better.
    pub trend: Reason,
    /// How crowded the angle is. Higher is harder.
    pub competition: Reason,
    /// How the idea would do next to the channel's own videos. Higher is
    /// better. `None` when the channel had no history when it was ranked.
    pub performance: Option<PerformanceReason>,
    /// The engine's model, for the record.
    pub model: String,
    pub ranked_at: SystemTime,
}

impl ThemeRanking {
    /// Composite weights, applied in code rather than asked of the engine
    /// so they stay visible and tunable. Holding a viewer and fit lead: an
    /// idea nobody stays for, or one the channel cannot own, is not worth
    /// making. Without a first line to judge, the other three share the
    /// whole in their own proportions.
    /// In hundredths, so that the sum is exact.
    pub const HOOK_WEIGHT: u32 = 30;
    pub const FIT_WEIGHT: u32 = 30;
    pub const TREND_WEIGHT: u32 = 20;
    pub const OPEN_WEIGHT: u32 = 20;
    /// The most past performance weighs, reached at
    /// [`Self::FULL_EVIDENCE`] videos; the others share the rest in their
    /// own proportions.
    pub const PERFORMANCE_WEIGHT: u32 = 25;
    /// Published videos at which past performance weighs fully. Fewer
    /// weigh less, so one lucky video cannot reorder the list.
    pub const FULL_EVIDENCE: u32 = 5;

    /// How much past performance weighs in the priority, in hundredths:
    /// nothing without history, up to [`Self::PERFORMANCE_WEIGHT`] as
    /// videos accumulate.
    pub fn performance_weight(&self) -> u32 {
        self.performance.map_or(0, |performance| {
            let videos = performance.evidence.basis.min(Self::FULL_EVIDENCE);
            Self::PERFORMANCE_WEIGHT * videos / Self::FULL_EVIDENCE
        })
    }

    /// The ranking key, 0–100: the weighted mean, a half rounded up.
    pub fn priority(&self) -> Score {
        let score = |reason: Reason| u32::from(reason.score.value());
        let mut sum = Self::FIT_WEIGHT * score(self.fit)
            + Self::TREND_WEIGHT * score(self.trend)
            + Self::OPEN_WEIGHT * (100 - score(self.competition));
        let mut weights = Self::FIT_WEIGHT + Self::TREND_WEIGHT + Self::OPEN_WEIGHT;
        if let Some(hook) = self.hook {
            sum += Self::HOOK_WEIGHT * score(hook);
            weights += Self::HOOK_WEIGHT;
        }
        // Past performance takes its share of the whole; the others keep
        // their proportions in what is left.
        let past = self.performance_weight();
        let past_score = self.performance.map_or(0, |past| score(past.reason));
        let sum = (100 - past) * sum + past * past_score * weights;
        let weights = 100 * weights;
        // At most 100: a weighted mean of scores of 0 to 100.
        Score::new(((sum + weights / 2) / weights) as u8)
    }

    /// The ranking is only as sure as its least sure reason.
    pub fn confidence(&self) -> Confidence {
        [self.fit, self.trend, self.competition]
            .into_iter()
            .chain(self.hook)
            .chain(self.performance.map(|performance| performance.reason))
            .map(|reason| reason.confidence)
            .fold(
                Confidence::new(1.0),
                |lowest, c| {
                    if c < lowest { c } else { lowest }
                },
            )
    }
}

/// A theme action that does not apply to its status (only suggested themes
/// can change).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a {0} theme cannot change")]
pub struct ThemeNotSuggested(pub ThemeStatus);

/// A video idea for a channel, inside one of its niches.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub id: ThemeId,
    pub owner: ProfileId,
    pub channel: ChannelId,
    pub niche: Niche,
    idea: ThemeIdea,
    status: ThemeStatus,
    ranking: Option<ThemeRanking>,
    pub suggested_at: SystemTime,
    /// Its place in the batch it was proposed in, from 0.
    pub position: u32,
    /// The job that proposed it, so a resumed job does not propose twice.
    pub suggestion_job: Option<JobId>,
    /// The name of the learned style it was suggested in the line of
    /// (#391), as the style was named then; `None` for a plain
    /// suggestion and an idea the user wrote. Shown to the user only.
    pub in_line_of: Option<String>,
    /// The format it was made for (#859), which its video starts in; `None`
    /// for an idea from before ideas had one, whose video follows its
    /// channel.
    pub format: Option<VideoFormat>,
}

/// Every stored field of a theme, for adapters that rebuild one.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeRecord {
    pub id: ThemeId,
    pub owner: ProfileId,
    pub channel: ChannelId,
    pub niche: Niche,
    pub idea: ThemeIdea,
    pub status: ThemeStatus,
    pub ranking: Option<ThemeRanking>,
    pub suggested_at: SystemTime,
    pub position: u32,
    pub suggestion_job: Option<JobId>,
    pub in_line_of: Option<String>,
    pub format: Option<VideoFormat>,
}

impl Theme {
    /// A freshly proposed, unranked theme.
    pub fn suggested(
        owner: ProfileId,
        channel: ChannelId,
        niche: Niche,
        idea: ThemeIdea,
        suggested_at: SystemTime,
        position: u32,
        suggestion_job: Option<JobId>,
    ) -> Self {
        Self {
            id: ThemeId::new(),
            owner,
            channel,
            niche,
            idea,
            status: ThemeStatus::Suggested,
            ranking: None,
            suggested_at,
            position,
            suggestion_job,
            in_line_of: None,
            format: None,
        }
    }

    /// The theme, made for a video of `format`.
    #[must_use]
    pub fn for_format(mut self, format: VideoFormat) -> Self {
        self.format = Some(format);
        self
    }

    /// The theme, marked as suggested in the line of the style named
    /// `style`.
    #[must_use]
    pub fn in_line_of(mut self, style: &str) -> Self {
        self.in_line_of = Some(style.to_owned());
        self
    }

    pub fn restore(record: ThemeRecord) -> Self {
        Self {
            id: record.id,
            owner: record.owner,
            channel: record.channel,
            niche: record.niche,
            idea: record.idea,
            status: record.status,
            ranking: record.ranking,
            suggested_at: record.suggested_at,
            position: record.position,
            suggestion_job: record.suggestion_job,
            in_line_of: record.in_line_of,
            format: record.format,
        }
    }

    pub fn idea(&self) -> &ThemeIdea {
        &self.idea
    }

    pub fn status(&self) -> ThemeStatus {
        self.status
    }

    pub fn ranking(&self) -> Option<&ThemeRanking> {
        self.ranking.as_ref()
    }

    fn ensure_suggested(&self) -> Result<(), ThemeNotSuggested> {
        match self.status {
            ThemeStatus::Suggested => Ok(()),
            status => Err(ThemeNotSuggested(status)),
        }
    }

    /// Replaces the idea. The old ranking judged the old text, so it is
    /// dropped and the theme waits to be ranked again.
    pub fn edit(&mut self, idea: ThemeIdea) -> Result<(), ThemeNotSuggested> {
        self.ensure_suggested()?;
        if idea != self.idea {
            self.idea = idea;
            self.ranking = None;
        }
        Ok(())
    }

    pub fn rank(&mut self, ranking: ThemeRanking) -> Result<(), ThemeNotSuggested> {
        self.ensure_suggested()?;
        self.ranking = Some(ranking);
        Ok(())
    }

    pub fn discard(&mut self) -> Result<(), ThemeNotSuggested> {
        self.ensure_suggested()?;
        self.status = ThemeStatus::Discarded;
        Ok(())
    }

    /// Approves the theme and returns the video project it starts, linked
    /// to its channel, niche and theme.
    pub fn approve(&mut self, now: SystemTime) -> Result<VideoProject, ThemeNotSuggested> {
        self.ensure_suggested()?;
        self.status = ThemeStatus::Approved;
        Ok(self.video(now))
    }

    /// A new video of an approved theme whose video the user deleted
    /// (#336); `None` for a theme that is not approved.
    pub fn start_again(&self, now: SystemTime) -> Option<VideoProject> {
        (self.status == ThemeStatus::Approved).then(|| self.video(now))
    }

    fn video(&self, now: SystemTime) -> VideoProject {
        VideoProject {
            id: VideoProjectId::new(),
            owner: self.owner,
            channel: Some(self.channel),
            niche: self.niche.clone(),
            theme: Some(self.id),
            title: self.idea.title.clone(),
            created_at: now,
            persona: None,
            format: self.format,
            production: None,
            hook_model: HookModel::default(),
            opening_text: true,
            spend_cap: SpendCap::Default,
            length: None,
            style: None,
            product: None,
            highlight: false,
        }
    }
}

/// Orders themes for the screen: ranked ones by priority, best first; then
/// unranked ones. Ties go to the newer batch, then to the order proposed.
pub fn rank_themes(themes: &mut [Theme]) {
    themes.sort_by_key(|theme| {
        (
            std::cmp::Reverse(theme.ranking().map(ThemeRanking::priority)),
            std::cmp::Reverse(theme.suggested_at),
            theme.position,
        )
    });
}

/// One video in production (CONTEXT.md). Script, assets, timeline and
/// publications arrive with their own slices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoProject {
    pub id: VideoProjectId,
    pub owner: ProfileId,
    /// Its channel; `None` for a loose video (#341), which holds what a
    /// channel would give it in its own [`VideoSettings`].
    pub channel: Option<ChannelId>,
    pub niche: Niche,
    /// The approved theme it started from; `None` for a loose video, which
    /// started from an idea typed for it.
    pub theme: Option<ThemeId>,
    /// The working title, copied from the theme when approved.
    pub title: String,
    pub created_at: SystemTime,
    /// The persona that narrates this video instead of the channel's
    /// default; `None` follows the channel.
    pub persona: Option<PersonaId>,
    /// Short or long, instead of the channel's default; `None` follows the
    /// channel.
    pub format: Option<VideoFormat>,
    /// How it is produced, instead of the channel's default mode; `None`
    /// follows the channel.
    pub production: Option<ProductionMode>,
    /// The model *Animated hook* makes its clips with (#862): a new video
    /// starts with today's, one from before keeps its own.
    pub hook_model: HookModel,
    /// Whether, as a Short, its cut starts with its idea's first line on
    /// screen (#863): a new video's does, one from before stays as it was.
    pub opening_text: bool,
    /// What it may cost before Bardo asks (#248, #268).
    pub spend_cap: SpendCap,
    /// How long its script runs instead of its format's length (#253);
    /// `None` follows the format.
    pub length: Option<VideoLength>,
    /// Its visual style instead of the channel's (#259); `None` follows
    /// the channel.
    pub style: Option<StyleChoice>,
    /// The product it advertises: an ad project (#275) keeps its product
    /// and starts at the Brief stage. `None` for every other video.
    pub product: Option<ProductId>,
    /// It is a highlight of a source video (#709): cut from a piece of it,
    /// with neither a script nor a narration. What it holds of the
    /// highlight is its `HighlightVideo`.
    pub highlight: bool,
}

/// What a Short may cost before Bardo asks, unless the user says
/// otherwise (#268).
pub const DEFAULT_SHORT_CAP: Money = Money::from_cents(500);

/// What a long video may cost before Bardo asks, unless the user says
/// otherwise (#268).
pub const DEFAULT_LONG_CAP: Money = Money::from_cents(2_000);

/// The cap a video of `format` has by default.
pub const fn default_spend_cap(format: VideoFormat) -> Money {
    match format {
        VideoFormat::Short => DEFAULT_SHORT_CAP,
        VideoFormat::Long => DEFAULT_LONG_CAP,
    }
}

/// A video's spend cap (#248, #268): what the video may cost before a
/// paid job of it asks first. A video has one from the start, so that
/// nothing set up by the user never means nothing asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpendCap {
    /// The default of the video's format, which it follows when the
    /// format changes. What a new project has.
    Default,
    /// The amount the user set.
    Own(Money),
    /// The user chose to have none.
    Off,
    /// A project from before videos started with a cap: it has none, and
    /// the user is offered the default once. Either answer ends the offer.
    NotOffered,
}

/// A stored spend cap that does not read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown spend cap: {0}")]
pub struct UnknownSpendCap(pub String);

impl SpendCap {
    /// The amount in force for a video of `format`; `None` without a cap.
    pub fn amount(self, format: VideoFormat) -> Option<Money> {
        match self {
            SpendCap::Default => Some(default_spend_cap(format)),
            SpendCap::Own(amount) => Some(amount),
            SpendCap::Off | SpendCap::NotOffered => None,
        }
    }

    /// The amount the user set, which is stored beside the code.
    pub fn own(self) -> Option<Money> {
        match self {
            SpendCap::Own(amount) => Some(amount),
            _ => None,
        }
    }

    /// Whether the default is still to be offered to the user.
    pub fn is_offer_due(self) -> bool {
        self == SpendCap::NotOffered
    }

    pub fn code(self) -> &'static str {
        match self {
            SpendCap::Default => "default",
            SpendCap::Own(_) => "own",
            SpendCap::Off => "off",
            SpendCap::NotOffered => "not_offered",
        }
    }

    /// The cap stored as `code`, with the user's `amount` beside it.
    pub fn restore(code: &str, amount: Option<Money>) -> Result<Self, UnknownSpendCap> {
        match (code, amount) {
            ("default", _) => Ok(SpendCap::Default),
            ("own", Some(amount)) => Ok(SpendCap::Own(amount)),
            ("off", _) => Ok(SpendCap::Off),
            ("not_offered", _) => Ok(SpendCap::NotOffered),
            _ => Err(UnknownSpendCap(code.to_owned())),
        }
    }
}

impl VideoProject {
    /// A loose video (#341): no project, no channel, no theme; its title
    /// is the idea's, and its niche the one its settings came with.
    pub fn loose(owner: ProfileId, idea: &ThemeIdea, niche: Niche, now: SystemTime) -> Self {
        Self {
            id: VideoProjectId::new(),
            owner,
            channel: None,
            niche,
            theme: None,
            title: idea.title().to_owned(),
            created_at: now,
            persona: None,
            format: None,
            production: None,
            hook_model: HookModel::default(),
            opening_text: true,
            spend_cap: SpendCap::Default,
            length: None,
            style: None,
            product: None,
            highlight: false,
        }
    }

    /// Whether it is a loose video: no channel, so nothing publishes it.
    pub fn is_loose(&self) -> bool {
        self.channel.is_none()
    }

    /// Whether it is a highlight of a source video.
    pub fn is_highlight(&self) -> bool {
        self.highlight
    }

    /// Whether the video advertises a product.
    pub fn is_ad(&self) -> bool {
        self.product.is_some()
    }

    /// What the video may cost before Bardo asks, given its channel's
    /// format; `None` without a cap.
    pub fn cap(&self, channel_default: VideoFormat) -> Option<Money> {
        self.spend_cap.amount(self.format(channel_default))
    }

    /// Who narrates the video: its own persona, else the channel's default.
    pub fn narrator(&self, channel_default: Option<PersonaId>) -> Option<PersonaId> {
        self.persona.or(channel_default)
    }

    /// What kind of video it is: its own format, else the channel's.
    pub fn format(&self, channel_default: VideoFormat) -> VideoFormat {
        self.format.unwrap_or(channel_default)
    }

    /// How it is produced: its own mode, else the channel's.
    pub fn production(&self, channel_default: ProductionMode) -> ProductionMode {
        self.production.unwrap_or(channel_default)
    }

    /// How its pictures are rendered: its own style, else the channel's.
    pub fn style(&self, channel_default: StyleChoice) -> StyleChoice {
        self.style.unwrap_or(channel_default)
    }

    /// What the script template asks for: its own length, else its
    /// format's. An ad's script runs 2 seconds under it, for the end
    /// card's tail.
    pub fn target_length(&self, format: VideoFormat) -> &'static str {
        if self.is_ad() {
            return self
                .length
                .map_or_else(|| format.ad_target_length(), VideoLength::ad_target_length);
        }
        self.length
            .map_or_else(|| format.target_length(), VideoLength::target_length)
    }

    /// The seconds `target_length` says, for what compares a script with
    /// them (#853).
    pub fn target_range(&self, format: VideoFormat) -> crate::TargetRange {
        self.length.map_or_else(
            || format.target_range(self.is_ad()),
            |length| length.target_range(self.is_ad()),
        )
    }

    /// The format its story is told as: its own, or a Short when it has a
    /// length of its own, which is never over three minutes.
    pub fn built_as(&self, format: VideoFormat) -> VideoFormat {
        self.length.map_or(format, |_| VideoFormat::Short)
    }

    /// How its script is built (#852).
    pub fn script_shape(&self, format: VideoFormat) -> &'static str {
        self.built_as(format).script_shape()
    }

    /// When its scene plan changes the picture (#862).
    pub fn scene_pace(&self, format: VideoFormat) -> &'static str {
        self.built_as(format).scene_pace()
    }
}

/// Persistence port for themes and the video projects they start, their
/// pinned graphics (#472) included. Shared with job worker threads.
pub trait ThemeRepository: crate::PinnedGraphicsRepository + Send + Sync {
    /// Every theme of the channel, in any status. The theme an approved
    /// ad angle became is not one of them: it holds an ad project's title
    /// and angle, and is reached by its id only.
    fn themes(&self, channel: ChannelId) -> Result<Vec<Theme>, RepositoryError>;

    fn theme(&self, id: ThemeId) -> Result<Option<Theme>, RepositoryError>;

    /// Inserts new themes and updates existing ones, all or none.
    fn save_themes(&self, themes: &[Theme]) -> Result<(), RepositoryError>;

    /// Saves the approved theme and the project it starts, all or none.
    fn start_project(&self, theme: &Theme, project: &VideoProject) -> Result<(), RepositoryError>;

    /// The channel's video projects, newest first.
    fn projects(&self, channel: ChannelId) -> Result<Vec<VideoProject>, RepositoryError>;

    fn project(&self, id: VideoProjectId) -> Result<Option<VideoProject>, RepositoryError>;

    /// Sets or clears (`None`) the persona that narrates the project.
    fn set_project_persona(
        &self,
        id: VideoProjectId,
        persona: Option<PersonaId>,
    ) -> Result<(), RepositoryError>;

    /// Sets or clears (`None`, the channel's) the project's format.
    fn set_project_format(
        &self,
        id: VideoProjectId,
        format: Option<VideoFormat>,
    ) -> Result<(), RepositoryError>;

    /// Sets or clears (`None`, the channel's) the project's production
    /// mode.
    fn set_project_production(
        &self,
        id: VideoProjectId,
        mode: Option<ProductionMode>,
    ) -> Result<(), RepositoryError>;

    /// Sets the model the project's animated hook is made with.
    fn set_project_hook_model(
        &self,
        id: VideoProjectId,
        model: HookModel,
    ) -> Result<(), RepositoryError>;

    /// Sets what the project may cost before Bardo asks.
    fn set_project_spend_cap(
        &self,
        id: VideoProjectId,
        cap: SpendCap,
    ) -> Result<(), RepositoryError>;

    /// Sets or clears (`None`, the format's) the project's length.
    fn set_project_length(
        &self,
        id: VideoProjectId,
        length: Option<VideoLength>,
    ) -> Result<(), RepositoryError>;

    /// Sets or clears (`None`, the channel's) the project's visual style.
    fn set_project_style(
        &self,
        id: VideoProjectId,
        style: Option<StyleChoice>,
    ) -> Result<(), RepositoryError>;

    /// Saves a new loose video (#341) with its settings, its media to go
    /// in `<folder>\<slug>-<short id>`, all or none.
    fn start_loose(
        &self,
        project: &VideoProject,
        settings: &VideoSettings,
        folder: &std::path::Path,
    ) -> Result<(), RepositoryError>;

    /// The owner's loose videos, newest first.
    fn loose_projects(&self, owner: ProfileId) -> Result<Vec<VideoProject>, RepositoryError>;

    /// The settings a video holds itself: a loose video's, and a video
    /// that was loose before it moved; `None` for every other video.
    fn video_settings(&self, id: VideoProjectId) -> Result<Option<VideoSettings>, RepositoryError>;

    /// Saves the settings a video holds itself; refused for a video that
    /// holds none (it follows its channel).
    fn save_video_settings(
        &self,
        id: VideoProjectId,
        settings: &VideoSettings,
    ) -> Result<(), RepositoryError>;

    /// Gives a loose video to `channel`; it keeps its settings, and its
    /// media follows by the media move.
    fn move_loose(&self, id: VideoProjectId, channel: ChannelId) -> Result<(), RepositoryError>;

    /// The captions, transition and motion the video holds itself (#390);
    /// empty for a video that follows its channel, and for one not found.
    fn own_cut(&self, id: VideoProjectId) -> Result<crate::OwnCut, RepositoryError>;

    /// Saves the video's own cut settings; an empty one follows the
    /// channel again.
    fn set_own_cut(&self, id: VideoProjectId, own: &crate::OwnCut) -> Result<(), RepositoryError>;

    /// The models the video picked for itself (#607); empty for a video
    /// that follows its channel, and for one not found.
    fn own_models(&self, id: VideoProjectId) -> Result<crate::VideoModels, RepositoryError>;

    /// Saves the models the video picked for itself; each one left out
    /// follows the channel again.
    fn set_own_models(
        &self,
        id: VideoProjectId,
        own: &crate::VideoModels,
    ) -> Result<(), RepositoryError>;

    /// What the video says for itself of the AI reviews that run by
    /// themselves (#789); nothing for one that follows its channel.
    fn own_reviews(&self, id: VideoProjectId) -> Result<crate::OwnReviewSwitches, RepositoryError>;

    fn set_own_reviews(
        &self,
        id: VideoProjectId,
        own: crate::OwnReviewSwitches,
    ) -> Result<(), RepositoryError>;

    /// Notes that the user opened the video at `at` (#397): the Overview
    /// features the video opened last.
    fn project_opened(&self, id: VideoProjectId, at: SystemTime) -> Result<(), RepositoryError>;

    /// When each of `owner`'s videos was opened last; a video never opened
    /// is left out.
    fn opened_projects(
        &self,
        owner: ProfileId,
    ) -> Result<Vec<(VideoProjectId, SystemTime)>, RepositoryError>;

    /// Notes that the user opened the video's cut in the editor at `at`.
    fn cut_opened(&self, id: VideoProjectId, at: SystemTime) -> Result<(), RepositoryError>;

    /// Whether the user ever opened the video's cut in the editor.
    fn was_cut_opened(&self, id: VideoProjectId) -> Result<bool, RepositoryError>;
}

impl<T: ThemeRepository + ?Sized> ThemeRepository for Arc<T> {
    fn start_loose(
        &self,
        project: &VideoProject,
        settings: &VideoSettings,
        folder: &std::path::Path,
    ) -> Result<(), RepositoryError> {
        (**self).start_loose(project, settings, folder)
    }

    fn loose_projects(&self, owner: ProfileId) -> Result<Vec<VideoProject>, RepositoryError> {
        (**self).loose_projects(owner)
    }

    fn video_settings(&self, id: VideoProjectId) -> Result<Option<VideoSettings>, RepositoryError> {
        (**self).video_settings(id)
    }

    fn save_video_settings(
        &self,
        id: VideoProjectId,
        settings: &VideoSettings,
    ) -> Result<(), RepositoryError> {
        (**self).save_video_settings(id, settings)
    }

    fn move_loose(&self, id: VideoProjectId, channel: ChannelId) -> Result<(), RepositoryError> {
        (**self).move_loose(id, channel)
    }

    fn own_cut(&self, id: VideoProjectId) -> Result<crate::OwnCut, RepositoryError> {
        (**self).own_cut(id)
    }

    fn set_own_cut(&self, id: VideoProjectId, own: &crate::OwnCut) -> Result<(), RepositoryError> {
        (**self).set_own_cut(id, own)
    }

    fn own_models(&self, id: VideoProjectId) -> Result<crate::VideoModels, RepositoryError> {
        (**self).own_models(id)
    }

    fn set_own_models(
        &self,
        id: VideoProjectId,
        own: &crate::VideoModels,
    ) -> Result<(), RepositoryError> {
        (**self).set_own_models(id, own)
    }

    fn own_reviews(&self, id: VideoProjectId) -> Result<crate::OwnReviewSwitches, RepositoryError> {
        (**self).own_reviews(id)
    }

    fn set_own_reviews(
        &self,
        id: VideoProjectId,
        own: crate::OwnReviewSwitches,
    ) -> Result<(), RepositoryError> {
        (**self).set_own_reviews(id, own)
    }

    fn project_opened(&self, id: VideoProjectId, at: SystemTime) -> Result<(), RepositoryError> {
        (**self).project_opened(id, at)
    }

    fn opened_projects(
        &self,
        owner: ProfileId,
    ) -> Result<Vec<(VideoProjectId, SystemTime)>, RepositoryError> {
        (**self).opened_projects(owner)
    }

    fn cut_opened(&self, id: VideoProjectId, at: SystemTime) -> Result<(), RepositoryError> {
        (**self).cut_opened(id, at)
    }

    fn was_cut_opened(&self, id: VideoProjectId) -> Result<bool, RepositoryError> {
        (**self).was_cut_opened(id)
    }

    fn themes(&self, channel: ChannelId) -> Result<Vec<Theme>, RepositoryError> {
        (**self).themes(channel)
    }

    fn theme(&self, id: ThemeId) -> Result<Option<Theme>, RepositoryError> {
        (**self).theme(id)
    }

    fn save_themes(&self, themes: &[Theme]) -> Result<(), RepositoryError> {
        (**self).save_themes(themes)
    }

    fn start_project(&self, theme: &Theme, project: &VideoProject) -> Result<(), RepositoryError> {
        (**self).start_project(theme, project)
    }

    fn projects(&self, channel: ChannelId) -> Result<Vec<VideoProject>, RepositoryError> {
        (**self).projects(channel)
    }

    fn project(&self, id: VideoProjectId) -> Result<Option<VideoProject>, RepositoryError> {
        (**self).project(id)
    }

    fn set_project_persona(
        &self,
        id: VideoProjectId,
        persona: Option<PersonaId>,
    ) -> Result<(), RepositoryError> {
        (**self).set_project_persona(id, persona)
    }

    fn set_project_format(
        &self,
        id: VideoProjectId,
        format: Option<VideoFormat>,
    ) -> Result<(), RepositoryError> {
        (**self).set_project_format(id, format)
    }

    fn set_project_production(
        &self,
        id: VideoProjectId,
        mode: Option<ProductionMode>,
    ) -> Result<(), RepositoryError> {
        (**self).set_project_production(id, mode)
    }

    fn set_project_hook_model(
        &self,
        id: VideoProjectId,
        model: HookModel,
    ) -> Result<(), RepositoryError> {
        (**self).set_project_hook_model(id, model)
    }

    fn set_project_spend_cap(
        &self,
        id: VideoProjectId,
        cap: SpendCap,
    ) -> Result<(), RepositoryError> {
        (**self).set_project_spend_cap(id, cap)
    }

    fn set_project_length(
        &self,
        id: VideoProjectId,
        length: Option<VideoLength>,
    ) -> Result<(), RepositoryError> {
        (**self).set_project_length(id, length)
    }

    fn set_project_style(
        &self,
        id: VideoProjectId,
        style: Option<StyleChoice>,
    ) -> Result<(), RepositoryError> {
        (**self).set_project_style(id, style)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000 + secs)
    }

    fn idea(title: &str) -> ThemeIdea {
        ThemeIdea::new(title, "An angle.").unwrap()
    }

    fn theme(title: &str) -> Theme {
        Theme::suggested(
            ProfileId::new(),
            ChannelId::new(),
            Niche::new("space history").unwrap(),
            idea(title),
            at(0),
            0,
            None,
        )
    }

    fn reason(score: u8, confidence: f64) -> Reason {
        Reason {
            score: Score::new(score),
            confidence: Confidence::new(confidence),
        }
    }

    fn ranking(fit: u8, trend: u8, competition: u8) -> ThemeRanking {
        ThemeRanking {
            hook: None,
            fit: reason(fit, 0.9),
            trend: reason(trend, 0.8),
            competition: reason(competition, 0.7),
            performance: None,
            model: "engine-1".into(),
            ranked_at: at(10),
        }
    }

    #[test]
    fn an_idea_is_trimmed_and_needs_a_title() {
        let idea =
            ThemeIdea::new("  Why Apollo 13 almost failed \n", " A tense retelling. ").unwrap();
        assert_eq!(idea.title(), "Why Apollo 13 almost failed");
        assert_eq!(idea.angle(), "A tense retelling.");
        assert!(ThemeIdea::new("Title only", "").is_ok());
        assert_eq!(
            ThemeIdea::new(" ", ""),
            Err(vec![ThemeFieldError::TitleRequired])
        );
    }

    #[test]
    fn idea_limits_count_characters_and_report_every_problem() {
        let title = "é".repeat(ThemeIdea::MAX_TITLE_CHARS);
        let angle = "é".repeat(ThemeIdea::MAX_ANGLE_CHARS);
        assert!(ThemeIdea::new(&title, &angle).is_ok());
        assert_eq!(
            ThemeIdea::new(&format!("{title}é"), &format!("{angle}é")),
            Err(vec![
                ThemeFieldError::TitleTooLong,
                ThemeFieldError::AngleTooLong
            ])
        );
    }

    #[test]
    fn same_title_ignores_case_and_spacing() {
        assert!(idea("The  Lost Cosmonauts").same_title(" the lost cosmonauts"));
        assert!(!idea("The Lost Cosmonauts").same_title("The Lost Cosmonaut"));
    }

    #[test]
    fn status_codes_round_trip() {
        for status in ThemeStatus::ALL {
            assert_eq!(status.code().parse::<ThemeStatus>(), Ok(status));
        }
        assert!("pending".parse::<ThemeStatus>().is_err());
    }

    fn holding(hook: u8, others: ThemeRanking) -> ThemeRanking {
        ThemeRanking {
            hook: Some(reason(hook, 0.6)),
            ..others
        }
    }

    #[test]
    fn a_first_line_is_one_line_and_may_be_absent() {
        let idea = ThemeIdea::opening_with("Title", "", "  The radio\n went  quiet. ").unwrap();
        assert_eq!(idea.first_line(), Some("The radio went quiet."));
        assert_eq!(ThemeIdea::new("Title", "").unwrap().first_line(), None);
        assert_eq!(
            ThemeIdea::opening_with("Title", "", " \n "),
            ThemeIdea::new("Title", "")
        );
        let line = "é".repeat(ThemeIdea::MAX_FIRST_LINE_CHARS);
        assert!(ThemeIdea::opening_with("Title", "", &line).is_ok());
        assert_eq!(
            ThemeIdea::opening_with("", "", &format!("{line}é")),
            Err(vec![
                ThemeFieldError::TitleRequired,
                ThemeFieldError::FirstLineTooLong
            ])
        );
    }

    #[test]
    fn priority_weighs_holding_a_viewer_fit_trend_and_open_space() {
        // 0.3·90 + 0.3·80 + 0.2·60 + 0.2·(100−40) = 27 + 24 + 12 + 12
        assert_eq!(holding(90, ranking(80, 60, 40)).priority(), Score::new(75));
        assert_eq!(holding(100, ranking(100, 100, 0)).priority(), Score::MAX);
        assert_eq!(holding(0, ranking(0, 0, 100)).priority(), Score::new(0));
        // A half goes up: 0.3·(5+0) + 0 + 0 = 1.5
        assert_eq!(holding(5, ranking(0, 0, 100)).priority(), Score::new(2));
    }

    #[test]
    fn without_a_first_line_the_other_three_share_the_weight() {
        // (30·80 + 20·60 + 20·(100−40)) / 70 = 4800 / 70 = 68.6
        assert_eq!(ranking(80, 60, 40).priority(), Score::new(69));
        assert_eq!(ranking(100, 100, 0).priority(), Score::MAX);
        assert_eq!(ranking(0, 0, 100).priority(), Score::new(0));
        assert!(ranking(90, 50, 50).priority() > ranking(50, 90, 50).priority());
    }

    #[test]
    fn ranking_confidence_is_the_least_sure_reason() {
        assert_eq!(ranking(1, 2, 3).confidence(), Confidence::new(0.7));
        assert_eq!(
            holding(1, ranking(1, 2, 3)).confidence(),
            Confidence::new(0.6)
        );
        let mut with_history = ranking(1, 2, 3);
        with_history.performance = Some(performance(50, 0.4, 5));
        assert_eq!(with_history.confidence(), Confidence::new(0.4));
    }

    fn performance(score: u8, confidence: f64, basis: u32) -> PerformanceReason {
        PerformanceReason {
            reason: reason(score, confidence),
            evidence: crate::PerformanceEvidence {
                scope: crate::EvidenceScope::Niche,
                average_views: 1_000,
                videos: basis,
                projected: 0,
                basis,
            },
        }
    }

    #[test]
    fn past_performance_weighs_more_as_videos_accumulate() {
        let without = ranking(80, 60, 40);
        assert_eq!(without.performance_weight(), 0);
        assert_eq!(without.priority(), Score::new(69));

        let with = |basis| {
            let mut ranking = ranking(80, 60, 40);
            ranking.performance = Some(performance(100, 0.9, basis));
            ranking
        };
        // One video: 5% of the priority. 0.95·68.57 + 0.05·100 = 70.1
        assert_eq!(with(1).performance_weight(), 5);
        assert_eq!(with(1).priority(), Score::new(70));
        // Five or more: the full 25%. 0.75·68.57 + 0.25·100 = 76.4
        assert_eq!(with(5).priority(), Score::new(76));
        assert_eq!(with(12).priority(), Score::new(76));
        // With a first line too: 0.75·75 + 0.25·100 = 81.25
        assert_eq!(holding(90, with(5)).priority(), Score::new(81));

        let mut flop = ranking(80, 60, 40);
        flop.performance = Some(performance(0, 0.9, 5));
        assert_eq!(flop.priority(), Score::new(51));
    }

    #[test]
    fn editing_changes_the_idea_and_drops_the_old_ranking() {
        let mut theme = theme("Old title");
        theme.rank(ranking(80, 60, 40)).unwrap();

        theme.edit(theme.idea().clone()).unwrap();
        assert!(
            theme.ranking().is_some(),
            "unchanged text keeps the ranking"
        );

        theme.edit(idea("New title")).unwrap();
        assert_eq!(theme.idea().title(), "New title");
        assert_eq!(theme.ranking(), None);
        assert_eq!(theme.status(), ThemeStatus::Suggested);

        // The first line was judged too.
        theme.rank(ranking(80, 60, 40)).unwrap();
        theme
            .edit(ThemeIdea::opening_with("New title", "An angle.", "It fell.").unwrap())
            .unwrap();
        assert_eq!(theme.ranking(), None);
    }

    #[test]
    fn a_video_starts_in_the_format_its_idea_was_made_for() {
        let mut long = theme("The lost cosmonauts").for_format(VideoFormat::Long);
        let project = long.approve(at(1)).unwrap();
        assert_eq!(project.format, Some(VideoFormat::Long));
        let again = long.start_again(at(2)).unwrap();
        assert_eq!(again.format, Some(VideoFormat::Long));
        // One from before ideas had a format follows its channel.
        assert_eq!(theme("Old").approve(at(1)).unwrap().format, None);
    }

    #[test]
    fn approving_starts_a_project_linked_to_channel_niche_and_theme() {
        let mut theme = theme("The lost cosmonauts");
        let project = theme.approve(at(99)).unwrap();
        assert_eq!(theme.status(), ThemeStatus::Approved);
        assert_eq!(project.channel, Some(theme.channel));
        assert_eq!(project.owner, theme.owner);
        assert_eq!(project.niche, theme.niche);
        assert_eq!(project.theme, Some(theme.id));
        assert_eq!(project.title, "The lost cosmonauts");
        assert_eq!(project.created_at, at(99));
        assert_eq!(project.persona, None, "follows the channel's persona");
    }

    #[test]
    fn a_new_project_has_the_default_cap_of_its_format() {
        let mut project = theme("The lost cosmonauts").approve(at(1)).unwrap();
        assert_eq!(project.spend_cap, SpendCap::Default);
        assert_eq!(
            project.cap(VideoFormat::Short),
            Some(Money::from_cents(500))
        );
        assert_eq!(
            project.cap(VideoFormat::Long),
            Some(Money::from_cents(2_000))
        );
        // Its own format decides, and the cap follows it.
        project.format = Some(VideoFormat::Long);
        assert_eq!(project.cap(VideoFormat::Short), Some(DEFAULT_LONG_CAP));

        project.spend_cap = SpendCap::Own(Money::from_cents(750));
        assert_eq!(
            project.cap(VideoFormat::Short),
            Some(Money::from_cents(750))
        );
        for none in [SpendCap::Off, SpendCap::NotOffered] {
            project.spend_cap = none;
            assert_eq!(project.cap(VideoFormat::Short), None);
        }
        assert!(SpendCap::NotOffered.is_offer_due());
        assert!(!SpendCap::Off.is_offer_due(), "the user answered");
    }

    #[test]
    fn a_spend_cap_is_stored_as_a_code_and_the_users_amount() {
        let own = SpendCap::Own(Money::from_cents(750));
        for cap in [SpendCap::Default, own, SpendCap::Off, SpendCap::NotOffered] {
            assert_eq!(SpendCap::restore(cap.code(), cap.own()), Ok(cap));
        }
        assert_eq!(
            SpendCap::restore("own", None),
            Err(UnknownSpendCap("own".into())),
            "an own cap without its amount"
        );
        assert!(SpendCap::restore("someday", None).is_err());
    }

    #[test]
    fn a_projects_own_persona_overrides_the_channels_default() {
        let mut project = theme("The lost cosmonauts").approve(at(1)).unwrap();
        let channel_default = PersonaId::new();
        assert_eq!(
            project.narrator(Some(channel_default)),
            Some(channel_default)
        );
        assert_eq!(project.narrator(None), None);

        let own = PersonaId::new();
        project.persona = Some(own);
        assert_eq!(project.narrator(Some(channel_default)), Some(own));
        assert_eq!(project.narrator(None), Some(own));
    }

    #[test]
    fn only_suggested_themes_change() {
        let mut approved = theme("A");
        approved.approve(at(1)).unwrap();
        let mut discarded = theme("B");
        discarded.discard().unwrap();
        assert_eq!(discarded.status(), ThemeStatus::Discarded);

        for theme in [&mut approved, &mut discarded] {
            let status = theme.status();
            assert_eq!(theme.edit(idea("C")), Err(ThemeNotSuggested(status)));
            assert_eq!(theme.discard(), Err(ThemeNotSuggested(status)));
            assert!(theme.approve(at(2)).is_err());
            assert!(theme.rank(ranking(1, 1, 1)).is_err());
        }
    }

    #[test]
    fn themes_rank_by_priority_with_unranked_last() {
        let mut low = theme("low");
        low.rank(ranking(10, 10, 90)).unwrap();
        let mut high = theme("high");
        high.rank(ranking(90, 90, 10)).unwrap();
        let mut unranked_second = theme("unranked second");
        unranked_second.position = 1;
        let unranked_first = theme("unranked first");
        let mut newer = theme("newer tie");
        newer.rank(ranking(10, 10, 90)).unwrap();
        newer.suggested_at = at(5);

        let mut themes = vec![unranked_second, low, unranked_first, high, newer];
        rank_themes(&mut themes);

        let order: Vec<_> = themes.iter().map(|t| t.idea().title()).collect();
        assert_eq!(
            order,
            [
                "high",
                "newer tie",
                "low",
                "unranked first",
                "unranked second"
            ]
        );
    }
}
