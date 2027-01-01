use std::collections::HashSet;
use std::fmt;
use std::sync::Arc;

use uuid::Uuid;

use crate::{
    CaptionHighlight, CaptionStyle, ClipFit, ClipModelRef, ContentLanguage, Country, ImageModelRef,
    Market, MotionDefault, PersonaId, ProductionMode, ProfileId, ProjectId, RepositoryError,
    StretchLimit, StyleChoice, ThumbnailLook, Transition, VideoFormat,
};

/// Identifies a channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChannelId(Uuid);

impl ChannelId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn as_uuid(&self) -> Uuid {
        self.0
    }
}

impl Default for ChannelId {
    fn default() -> Self {
        Self::new()
    }
}

impl From<Uuid> for ChannelId {
    fn from(value: Uuid) -> Self {
        Self(value)
    }
}

impl fmt::Display for ChannelId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Raw channel fields as the user typed them, before validation.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChannelDraft {
    pub name: String,
    pub niche: String,
    pub themes: Vec<String>,
    pub aesthetic_notes: String,
    pub language: ContentLanguage,
    pub country: Country,
    /// Short or long videos, unless a video picks the other.
    pub format: VideoFormat,
    /// The persona the channel's videos use unless a video overrides it.
    pub default_persona: Option<PersonaId>,
    /// The video model the channel's clips use unless a scene picks
    /// another; `None` uses the app's default.
    pub clip_model: Option<ClipModelRef>,
    /// The take model the channel's takes use unless a take picks another
    /// (#192); `None` uses the app's default.
    pub take_model: Option<ClipModelRef>,
    /// The picture model the channel's pictures are drawn with (#573);
    /// `None` uses the app's default picture model.
    pub picture_model: Option<ImageModelRef>,
    /// Who writes the text of the channel's videos, and with which main
    /// model (#607); `None` uses Settings'.
    pub text_model: Option<crate::TextModelRef>,
    /// Who checks what is written for the channel's videos (#787); `None`
    /// uses Settings'.
    pub checker: Option<crate::Checker>,
    /// Which AI reviews run by themselves on the channel's videos (#789);
    /// none until the user turns one on.
    pub reviews: crate::ReviewSwitches,
    /// How the captions of the channel's new projects look.
    pub caption_style: CaptionStyle,
    /// Whether the captions of the channel's new projects light the
    /// spoken word, and in which colour.
    pub caption_highlight: CaptionHighlight,
    /// How the text of the channel's YouTube thumbnails looks.
    pub thumbnail_look: ThumbnailLook,
    /// The transition the editor puts on a cut, unless the user picks
    /// another.
    pub transition: Transition,
    /// The motions a new rough cut gives its scenes.
    pub motion: MotionDefault,
    /// How the channel's videos are produced unless a video picks another
    /// mode (#248).
    pub production: ProductionMode,
    /// The visual style of the channel's videos unless a video picks
    /// another (#259).
    pub style: StyleChoice,
    /// How the channel's clips are asked of a model of fixed lengths
    /// (#260).
    pub clip_fit: ClipFit,
    /// How far a clip is stretched under [`ClipFit::Stretch`]; kept while
    /// the channel covers every scene, for when it stretches again.
    pub stretch_limit: StretchLimit,
    /// Whether the channel's scene clips start as cheap drafts (#604),
    /// with the model's draft tier, and become finals only once the user
    /// approved them. Off makes clips as before.
    pub clip_drafts: bool,
    /// How far a dossier research of the channel's videos goes (#436);
    /// `None` follows the profile's default in Settings › Dossier.
    pub research_depth: Option<crate::ResearchDepth>,
    /// The finish the channel's new cuts start in (#445).
    pub finish: crate::Finish,
    /// How the channel's composed scenes look (#472). `None` for a new
    /// channel's starting graphics: the first no other channel of the
    /// profile uses (`crate::starting_graphics`), which the app picks when
    /// it creates the channel; on an edit, the graphics the channel has
    /// (a form that does not show them keeps them); validated alone, the
    /// first of the catalog.
    pub graphics: Option<crate::Graphics>,
    /// Whether the scene planner is told about composed scenes and may
    /// propose them (#504). `None` for a new channel's: on; on an edit,
    /// what the channel has.
    pub propose_composed: Option<bool>,
    /// Whether the scene planner may propose custom scenes (#741). `None`
    /// for a new channel's: off, since they are paid; on an edit, what the
    /// channel has.
    pub propose_custom: Option<bool>,
    /// Whether the scene planner may propose relief maps (#735). `None` for
    /// a new channel's: off; on an edit, what the channel has.
    pub propose_maps: Option<bool>,
}

/// Why a draft is not a valid channel. One entry per offending field, so a
/// form can show every problem at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChannelFieldError {
    NameRequired,
    NameTooLong,
    NicheTooLong,
    TooManyThemes,
    ThemeTooLong,
    AestheticNotesTooLong,
}

impl ChannelFieldError {
    pub const ALL: [ChannelFieldError; 6] = [
        ChannelFieldError::NameRequired,
        ChannelFieldError::NameTooLong,
        ChannelFieldError::NicheTooLong,
        ChannelFieldError::TooManyThemes,
        ChannelFieldError::ThemeTooLong,
        ChannelFieldError::AestheticNotesTooLong,
    ];
}

/// The user-editable part of a channel, always valid: name present, text
/// within limits, themes trimmed and without duplicates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelDetails {
    name: String,
    niche: String,
    themes: Vec<String>,
    aesthetic_notes: String,
    language: ContentLanguage,
    country: Country,
    format: VideoFormat,
    default_persona: Option<PersonaId>,
    clip_model: Option<ClipModelRef>,
    take_model: Option<ClipModelRef>,
    picture_model: Option<ImageModelRef>,
    text_model: Option<crate::TextModelRef>,
    checker: Option<crate::Checker>,
    reviews: crate::ReviewSwitches,
    caption_style: CaptionStyle,
    caption_highlight: CaptionHighlight,
    thumbnail_look: ThumbnailLook,
    transition: Transition,
    motion: MotionDefault,
    production: ProductionMode,
    style: StyleChoice,
    clip_fit: ClipFit,
    stretch_limit: StretchLimit,
    clip_drafts: bool,
    research_depth: Option<crate::ResearchDepth>,
    finish: crate::Finish,
    graphics: crate::Graphics,
    propose_composed: bool,
    propose_custom: bool,
    propose_maps: bool,
}

impl ChannelDetails {
    /// Limits are in characters, not bytes, so accents count once.
    pub const MAX_NAME_CHARS: usize = 100;
    pub const MAX_NICHE_CHARS: usize = 100;
    pub const MAX_THEMES: usize = 30;
    pub const MAX_THEME_CHARS: usize = 100;
    pub const MAX_AESTHETIC_NOTES_CHARS: usize = 2000;

    /// Validates and normalizes a draft. Surrounding whitespace is trimmed,
    /// blank themes are dropped and repeated themes (ignoring case) are kept
    /// once, in their first position.
    pub fn validate(draft: ChannelDraft) -> Result<Self, Vec<ChannelFieldError>> {
        let mut errors = Vec::new();

        let name = draft.name.trim().to_owned();
        if name.is_empty() {
            errors.push(ChannelFieldError::NameRequired);
        } else if too_long(&name, Self::MAX_NAME_CHARS) {
            errors.push(ChannelFieldError::NameTooLong);
        }

        let niche = draft.niche.trim().to_owned();
        if too_long(&niche, Self::MAX_NICHE_CHARS) {
            errors.push(ChannelFieldError::NicheTooLong);
        }

        let themes = normalize_themes(draft.themes);
        if themes.len() > Self::MAX_THEMES {
            errors.push(ChannelFieldError::TooManyThemes);
        }
        if themes
            .iter()
            .any(|theme| too_long(theme, Self::MAX_THEME_CHARS))
        {
            errors.push(ChannelFieldError::ThemeTooLong);
        }

        let aesthetic_notes = draft.aesthetic_notes.trim().to_owned();
        if too_long(&aesthetic_notes, Self::MAX_AESTHETIC_NOTES_CHARS) {
            errors.push(ChannelFieldError::AestheticNotesTooLong);
        }

        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(Self {
            name,
            niche,
            themes,
            aesthetic_notes,
            language: draft.language,
            country: draft.country,
            format: draft.format,
            default_persona: draft.default_persona,
            clip_model: draft.clip_model,
            take_model: draft.take_model,
            picture_model: draft.picture_model,
            text_model: draft.text_model,
            checker: draft.checker,
            reviews: draft.reviews,
            caption_style: draft.caption_style,
            caption_highlight: draft.caption_highlight,
            thumbnail_look: draft.thumbnail_look,
            transition: draft.transition,
            motion: draft.motion,
            production: draft.production,
            style: draft.style,
            clip_fit: draft.clip_fit,
            stretch_limit: draft.stretch_limit,
            clip_drafts: draft.clip_drafts,
            research_depth: draft.research_depth,
            finish: draft.finish,
            graphics: draft.graphics.unwrap_or_default(),
            propose_composed: draft.propose_composed.unwrap_or(true),
            propose_custom: draft.propose_custom.unwrap_or(false),
            propose_maps: draft.propose_maps.unwrap_or(false),
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn niche(&self) -> &str {
        &self.niche
    }

    pub fn themes(&self) -> &[String] {
        &self.themes
    }

    pub fn aesthetic_notes(&self) -> &str {
        &self.aesthetic_notes
    }

    pub fn language(&self) -> ContentLanguage {
        self.language
    }

    pub fn country(&self) -> Country {
        self.country
    }

    /// Short or long videos, unless a video picks the other.
    pub fn format(&self) -> VideoFormat {
        self.format
    }

    /// Whether the persona exists for this owner is the app's to check.
    pub fn default_persona(&self) -> Option<PersonaId> {
        self.default_persona
    }

    /// Whether the provider offers the model is the app's to check.
    pub fn clip_model(&self) -> Option<&ClipModelRef> {
        self.clip_model.as_ref()
    }

    /// Whether the provider offers the model is the app's to check.
    pub fn take_model(&self) -> Option<&ClipModelRef> {
        self.take_model.as_ref()
    }

    /// The channel's own picture model (#573); whether it is offered is
    /// the app's to check.
    pub fn picture_model(&self) -> Option<&ImageModelRef> {
        self.picture_model.as_ref()
    }

    /// Who writes the text of the channel's videos (#607); whether the
    /// model is offered is the app's to check.
    pub fn text_model(&self) -> Option<&crate::TextModelRef> {
        self.text_model.as_ref()
    }

    /// Who checks what is written for the channel's videos (#787).
    pub fn checker(&self) -> Option<&crate::Checker> {
        self.checker.as_ref()
    }

    /// Which AI reviews run by themselves on the channel's videos (#789).
    pub fn reviews(&self) -> crate::ReviewSwitches {
        self.reviews
    }

    /// How the captions of the channel's new projects look.
    pub fn caption_style(&self) -> CaptionStyle {
        self.caption_style
    }

    /// Whether the captions of the channel's new projects light the spoken
    /// word, and in which colour.
    pub fn caption_highlight(&self) -> CaptionHighlight {
        self.caption_highlight
    }

    /// How the text of the channel's YouTube thumbnails looks.
    pub fn thumbnail_look(&self) -> ThumbnailLook {
        self.thumbnail_look
    }

    /// The transition the editor puts on a cut unless the user picks
    /// another.
    pub fn transition(&self) -> Transition {
        self.transition
    }

    /// The motions a new rough cut gives its scenes.
    pub fn motion(&self) -> MotionDefault {
        self.motion
    }

    /// How the channel's videos are produced unless a video picks another
    /// mode.
    pub fn production(&self) -> ProductionMode {
        self.production
    }

    /// The visual style of the channel's videos unless a video picks
    /// another.
    pub fn style(&self) -> StyleChoice {
        self.style
    }

    /// How the channel's clips are asked of a model of fixed lengths.
    pub fn clip_fit(&self) -> ClipFit {
        self.clip_fit
    }

    /// How far a clip is stretched when the channel stretches clips.
    pub fn stretch_limit(&self) -> StretchLimit {
        self.stretch_limit
    }

    /// Whether the channel's scene clips start as drafts (#604).
    pub fn clip_drafts(&self) -> bool {
        self.clip_drafts
    }

    /// How far a dossier research of the channel's videos goes; `None`
    /// follows the profile's default.
    pub fn research_depth(&self) -> Option<crate::ResearchDepth> {
        self.research_depth
    }

    /// The finish the channel's new cuts start in.
    pub fn finish(&self) -> crate::Finish {
        self.finish
    }

    /// How the channel's composed scenes look (#472), or a loose video's.
    pub fn graphics(&self) -> crate::Graphics {
        self.graphics
    }

    /// The same details with `graphics`.
    pub fn with_graphics(mut self, graphics: crate::Graphics) -> Self {
        self.graphics = graphics;
        self
    }

    /// Whether the scene planner may propose composed scenes (#504).
    pub fn propose_composed(&self) -> bool {
        self.propose_composed
    }

    /// Whether the scene planner may propose custom scenes (#741): off
    /// until the user turns it on.
    pub fn propose_custom(&self) -> bool {
        self.propose_custom
    }

    /// Whether the scene planner may propose relief maps (#735): off until
    /// the user turns it on.
    pub fn propose_maps(&self) -> bool {
        self.propose_maps
    }

    /// The limit the channel's next clips stretch within; `None` when
    /// every clip covers its scene.
    pub fn clip_stretch(&self) -> Option<StretchLimit> {
        (self.clip_fit == ClipFit::Stretch).then_some(self.stretch_limit)
    }

    /// The audience the channel aims at, for market research.
    pub fn market(&self) -> Market {
        Market::new(self.country, self.language)
    }

    /// Whether two channel names would read as the same to the user.
    pub fn same_name(&self, other: &str) -> bool {
        self.name.to_lowercase() == other.trim().to_lowercase()
    }
}

impl From<&ChannelDetails> for ChannelDraft {
    fn from(details: &ChannelDetails) -> Self {
        Self {
            name: details.name.clone(),
            niche: details.niche.clone(),
            themes: details.themes.clone(),
            aesthetic_notes: details.aesthetic_notes.clone(),
            language: details.language,
            country: details.country,
            format: details.format,
            default_persona: details.default_persona,
            clip_model: details.clip_model.clone(),
            take_model: details.take_model.clone(),
            picture_model: details.picture_model.clone(),
            text_model: details.text_model.clone(),
            checker: details.checker.clone(),
            reviews: details.reviews,
            caption_style: details.caption_style,
            caption_highlight: details.caption_highlight,
            thumbnail_look: details.thumbnail_look,
            transition: details.transition,
            motion: details.motion,
            production: details.production,
            style: details.style,
            clip_fit: details.clip_fit,
            stretch_limit: details.stretch_limit,
            clip_drafts: details.clip_drafts,
            research_depth: details.research_depth,
            finish: details.finish,
            graphics: Some(details.graphics),
            propose_composed: Some(details.propose_composed),
            propose_custom: Some(details.propose_custom),
            propose_maps: Some(details.propose_maps),
        }
    }
}

fn too_long(text: &str, max_chars: usize) -> bool {
    text.chars().count() > max_chars
}

fn normalize_themes(themes: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    themes
        .into_iter()
        .map(|theme| theme.trim().to_owned())
        .filter(|theme| !theme.is_empty() && seen.insert(theme.to_lowercase()))
        .collect()
}

/// A brand the user runs on one or more networks (CONTEXT.md), in one
/// project (ADR-0047).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    pub id: ChannelId,
    pub owner: ProfileId,
    /// The project that owns it, and through it its themes and videos.
    pub project: ProjectId,
    pub details: ChannelDetails,
}

impl Channel {
    pub fn new(owner: ProfileId, project: ProjectId, details: ChannelDetails) -> Self {
        Self {
            id: ChannelId::new(),
            owner,
            project,
            details,
        }
    }
}

/// Persistence port for channels.
pub trait ChannelRepository: Send + Sync {
    /// The owner's channels, ordered by name.
    fn list(&self, owner: ProfileId) -> Result<Vec<Channel>, RepositoryError>;

    fn get(&self, id: ChannelId) -> Result<Option<Channel>, RepositoryError>;

    /// Inserts or updates the channel.
    fn save(&self, channel: &Channel) -> Result<(), RepositoryError>;
}

impl<T: ChannelRepository + ?Sized> ChannelRepository for Arc<T> {
    fn list(&self, owner: ProfileId) -> Result<Vec<Channel>, RepositoryError> {
        (**self).list(owner)
    }

    fn get(&self, id: ChannelId) -> Result<Option<Channel>, RepositoryError> {
        (**self).get(id)
    }

    fn save(&self, channel: &Channel) -> Result<(), RepositoryError> {
        (**self).save(channel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(name: &str) -> ChannelDraft {
        ChannelDraft {
            name: name.into(),
            ..ChannelDraft::default()
        }
    }

    fn errors(draft: ChannelDraft) -> Vec<ChannelFieldError> {
        ChannelDetails::validate(draft).unwrap_err()
    }

    #[test]
    fn a_name_is_enough_for_a_channel() {
        let details = ChannelDetails::validate(draft("Space Archives")).unwrap();
        assert_eq!(details.name(), "Space Archives");
        assert_eq!(details.niche(), "");
        assert!(details.themes().is_empty());
        assert_eq!(details.language(), ContentLanguage::English);
        assert_eq!(details.country(), Country::UnitedStates);
        assert_eq!(details.format(), VideoFormat::Short);
    }

    #[test]
    fn name_is_required() {
        assert_eq!(errors(draft("")), [ChannelFieldError::NameRequired]);
        assert_eq!(errors(draft("  \t ")), [ChannelFieldError::NameRequired]);
    }

    #[test]
    fn text_fields_are_trimmed() {
        let details = ChannelDetails::validate(ChannelDraft {
            name: "  Space Archives ".into(),
            niche: " space history\n".into(),
            aesthetic_notes: "\n dark, archival footage \n".into(),
            ..ChannelDraft::default()
        })
        .unwrap();
        assert_eq!(details.name(), "Space Archives");
        assert_eq!(details.niche(), "space history");
        assert_eq!(details.aesthetic_notes(), "dark, archival footage");
    }

    #[test]
    fn length_limits_count_characters_not_bytes() {
        let at_limit = "é".repeat(ChannelDetails::MAX_NAME_CHARS);
        assert!(ChannelDetails::validate(draft(&at_limit)).is_ok());

        let over = "é".repeat(ChannelDetails::MAX_NAME_CHARS + 1);
        assert_eq!(errors(draft(&over)), [ChannelFieldError::NameTooLong]);
    }

    #[test]
    fn every_invalid_field_is_reported() {
        let long = |n: usize| "x".repeat(n + 1);
        let found = errors(ChannelDraft {
            name: String::new(),
            niche: long(ChannelDetails::MAX_NICHE_CHARS),
            themes: vec![long(ChannelDetails::MAX_THEME_CHARS)],
            aesthetic_notes: long(ChannelDetails::MAX_AESTHETIC_NOTES_CHARS),
            ..ChannelDraft::default()
        });
        assert_eq!(
            found,
            [
                ChannelFieldError::NameRequired,
                ChannelFieldError::NicheTooLong,
                ChannelFieldError::ThemeTooLong,
                ChannelFieldError::AestheticNotesTooLong,
            ]
        );
    }

    #[test]
    fn themes_are_trimmed_deduplicated_and_blank_ones_dropped() {
        let details = ChannelDetails::validate(ChannelDraft {
            themes: vec![
                " Apollo program ".into(),
                "".into(),
                "Cold War".into(),
                "apollo PROGRAM".into(),
                "   ".into(),
            ],
            ..draft("Space Archives")
        })
        .unwrap();
        assert_eq!(details.themes(), ["Apollo program", "Cold War"]);
    }

    #[test]
    fn theme_count_is_limited_after_deduplication() {
        let distinct: Vec<String> = (0..=ChannelDetails::MAX_THEMES)
            .map(|i| format!("theme {i}"))
            .collect();
        assert_eq!(
            errors(ChannelDraft {
                themes: distinct,
                ..draft("Space Archives")
            }),
            [ChannelFieldError::TooManyThemes]
        );

        let repeated = vec!["same".to_owned(); ChannelDetails::MAX_THEMES + 5];
        assert!(
            ChannelDetails::validate(ChannelDraft {
                themes: repeated,
                ..draft("Space Archives")
            })
            .is_ok()
        );
    }

    #[test]
    fn a_valid_channel_round_trips_through_a_draft() {
        let details = ChannelDetails::validate(ChannelDraft {
            name: "Arquivos do Espaço".into(),
            niche: "história espacial".into(),
            themes: vec!["Apollo".into(), "Guerra Fria".into()],
            aesthetic_notes: "escuro, imagens de arquivo".into(),
            language: ContentLanguage::Portuguese,
            country: Country::Brazil,
            format: VideoFormat::Long,
            default_persona: Some(PersonaId::new()),
            clip_model: Some(ClipModelRef::new(crate::Provider::Higgsfield, "kling").unwrap()),
            picture_model: Some(
                ImageModelRef::new(crate::Provider::OpenAi, "gpt-image-2.6-flare/medium").unwrap(),
            ),
            text_model: Some(
                crate::TextModelRef::new(crate::TextProvider::Google, "gemini-4-neon").unwrap(),
            ),
            checker: Some(crate::Checker::SameAsWriter),
            reviews: crate::ReviewSwitches::default().with(crate::ReviewKind::Script, true),
            take_model: Some(
                ClipModelRef::new(
                    crate::Provider::Higgsfield,
                    "kling-video/v3/motion-control/pro",
                )
                .unwrap(),
            ),
            caption_style: crate::CaptionStyle::Punch,
            caption_highlight: crate::CaptionHighlight::Pink,
            thumbnail_look: crate::ThumbnailLook::Banner,
            transition: crate::Transition::new(crate::TransitionKind::ZoomIn, 30),
            motion: crate::MotionDefault::new(
                crate::MotionPattern::Same(crate::MotionKind::PanUp),
                crate::MotionStrength::Strong,
            ),
            production: ProductionMode::Economy,
            style: StyleChoice::Catalog(crate::VisualStyle::Manga),
            propose_custom: Some(true),
            propose_maps: Some(true),
            clip_fit: ClipFit::Cover,
            stretch_limit: StretchLimit::new(25),
            clip_drafts: true,
            research_depth: None,
            finish: crate::Finish::Cinematic,
            graphics: Some(crate::STARTING_GRAPHICS[3].graphics),
            propose_composed: Some(false),
        })
        .unwrap();
        assert!(!details.propose_composed());
        let fresh = ChannelDetails::validate(draft("New")).unwrap();
        assert!(fresh.propose_composed(), "on for a new channel");
        assert!(!fresh.propose_custom(), "off for every channel: it is paid");
        assert!(!fresh.propose_maps(), "off for every channel");
        assert_eq!(details.graphics(), crate::STARTING_GRAPHICS[3].graphics);
        assert_eq!(details.clip_fit(), ClipFit::Cover);
        assert_eq!(details.stretch_limit(), StretchLimit::new(25));
        assert!(details.clip_drafts());
        assert_eq!(details.finish(), crate::Finish::Cinematic);
        assert_eq!(details.clip_stretch(), None, "it covers every scene");
        let stretching = ChannelDetails::validate(ChannelDraft {
            clip_fit: ClipFit::Stretch,
            ..ChannelDraft::from(&details)
        })
        .unwrap();
        assert_eq!(stretching.clip_stretch(), Some(StretchLimit::new(25)));
        assert_eq!(
            details.style(),
            StyleChoice::Catalog(crate::VisualStyle::Manga)
        );
        assert_eq!(
            ChannelDetails::validate(ChannelDraft::from(&details)),
            Ok(details)
        );
    }

    #[test]
    fn same_name_ignores_case_and_surrounding_spaces() {
        let details = ChannelDetails::validate(draft("Arquivos do Espaço")).unwrap();
        assert!(details.same_name("  arquivos do ESPAÇO "));
        assert!(!details.same_name("Arquivos do Espaço 2"));
    }

    #[test]
    fn new_channels_get_distinct_ids_and_keep_their_owner() {
        let owner = ProfileId::new();
        let details = ChannelDetails::validate(draft("A")).unwrap();
        let project = ProjectId::new();
        let a = Channel::new(owner, project, details.clone());
        let b = Channel::new(owner, project, details);
        assert_ne!(a.id, b.id);
        assert_eq!(a.owner, owner);
        assert_eq!(a.project, project);
    }
}
