use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

use uuid::Uuid;

use crate::{
    Accent, AnalysisLimit, ChatPlacement, DEFAULT_CUT_FLOOR, DecisionEngineId, Density, HelpModel,
    InterfaceSize, MetricsSyncOnStart, PrivacyConsent, RepositoryError, ScenesView, Score,
    SidebarMode, StartScreen, UiStyle, UiThemePreference,
};

/// Identifies a user profile. Every entity carries the owning profile so more
/// profiles can exist later without a migration (ADR-0005).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProfileId(Uuid);

impl ProfileId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn as_uuid(&self) -> Uuid {
        self.0
    }
}

impl Default for ProfileId {
    fn default() -> Self {
        Self::new()
    }
}

impl From<Uuid> for ProfileId {
    fn from(value: Uuid) -> Self {
        Self(value)
    }
}

impl fmt::Display for ProfileId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Language of the app's own interface. Content language belongs to channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum UiLanguage {
    #[default]
    EnUs,
    PtBr,
}

impl UiLanguage {
    pub const ALL: [UiLanguage; 2] = [UiLanguage::PtBr, UiLanguage::EnUs];

    /// BCP 47 tag, also the name of the language's resource file.
    pub fn tag(self) -> &'static str {
        match self {
            UiLanguage::EnUs => "en-US",
            UiLanguage::PtBr => "pt-BR",
        }
    }
}

impl fmt::Display for UiLanguage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.tag())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unsupported UI language: {0}")]
pub struct UnsupportedLanguage(pub String);

impl FromStr for UiLanguage {
    type Err = UnsupportedLanguage;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        UiLanguage::ALL
            .into_iter()
            .find(|language| language.tag().eq_ignore_ascii_case(s))
            .ok_or_else(|| UnsupportedLanguage(s.to_owned()))
    }
}

/// The local owner of all data. Single user today, no login (CONTEXT.md).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserProfile {
    pub id: ProfileId,
    pub ui_language: UiLanguage,
    pub ui_theme: UiThemePreference,
    /// The interface style every screen is arranged and shaped in.
    pub ui_style: UiStyle,
    /// How a video's scenes are shown: the style's own way until the user
    /// picks the table or the gallery.
    pub scenes_view: ScenesView,
    /// The color of the primary action and of what is chosen, under base
    /// themes.
    pub ui_accent: Accent,
    /// How much fits on screen.
    pub ui_density: Density,
    /// How large type and spacing are drawn, together.
    pub ui_size: InterfaceSize,
    /// Whether the navigation shows whole, collapsed, or by the window.
    pub ui_sidebar: SidebarMode,
    /// What Bardo opens on.
    pub start_screen: StartScreen,
    /// When a start syncs publication metrics by itself.
    pub metrics_sync: MetricsSyncOnStart,
    /// The score a cut suggestion needs to show unless the user asks for
    /// all of them.
    pub cut_suggestion_floor: Score,
    /// Which engine ranks themes and scores cut points.
    pub decision_engine: DecisionEngineId,
    /// Whether a screen's "Tour this screen" button is marked new until its
    /// tour is completed or dismissed.
    pub offer_screen_tours: bool,
    /// Whether the user put the steps of the first use away (#902): the
    /// Overview shows them until the first video, unless this is on.
    pub first_steps_skipped: bool,
    /// Whether the background agent publishes scheduled posts while Bardo
    /// is closed (ADR-0006). Off until the user turns it on.
    pub background_agent: bool,
    /// Whether Bardo backs up the database once a week by itself
    /// (ADR-0010). On until the user turns it off.
    pub auto_backup: bool,
    /// Whether Bardo looks for a newer release when it opens and once a
    /// day (ADR-0011). On until the user turns it off.
    pub update_check: bool,
    /// Whether an open video shows its summary (narrator, format, length,
    /// style, mode, spend) under its title (#366). On until the user
    /// collapses it, for every video.
    pub video_summary: bool,
    /// Where the scene chat opens (#371): beside the scene until the user
    /// picks the bottom dock or the floating box.
    pub chat_placement: ChatPlacement,
    /// The most minutes of one reference video Bardo analyses when it
    /// learns a style (#384): 10 until the user changes it.
    pub analysis_limit: AnalysisLimit,
    /// Which model answers Ask Bardo (#421): the quick one until the user
    /// picks the main one.
    pub help_model: HelpModel,
    /// How far a dossier research goes (#436): Full until the user picks
    /// another in Settings › Dossier; a channel may override it.
    pub research_depth: crate::ResearchDepth,
    /// Whether media under a ShareAlike licence are offered (#439): off
    /// until the user turns it on in Settings › Dossier.
    pub allow_share_alike: bool,
    /// Which model reads a dossier's candidates in the media review
    /// (#441): the quick one until the user picks the main one in
    /// Settings › Dossier.
    pub media_review_model: crate::ReviewModel,
    /// Which model reads the drawn pictures of the scenes in their AI
    /// review (#791): the main one until the user picks the quick one.
    pub picture_review_model: crate::ReviewModel,
    /// The reuse share above which a video shows the reuse notice (#444):
    /// 40% until the user changes it in Settings › Checks.
    pub reuse_threshold: crate::ReuseThreshold,
    /// The share of what Bardo compares between a channel's videos that
    /// may repeat before the variety notice shows (#476), and how many of
    /// the channel's last videos it compares with: 70% and 5 until the
    /// user changes them in Settings › Checks.
    pub variety_threshold: crate::VarietyThreshold,
    pub variety_look_back: crate::LookBack,
    /// How long one picture may stay unchanged in a Short and in a long
    /// video before the pacing check lists it (#475).
    pub still_limits: crate::StillLimits,
    /// What the measures of excerpts for commentary are compared with
    /// (#479).
    pub excerpt_limits: crate::ExcerptLimits,
    /// The Claude Code file the user chose for the Claude plan (#547,
    /// ADR-0060): it wins over the installations Bardo finds. None until
    /// they choose one, and again once they ask to use the one found.
    pub claude_code_path: Option<std::path::PathBuf>,
    /// Which route Claude text takes first (#548, ADR-0060): the API key
    /// until the user picks the Claude plan.
    pub claude_route: crate::ClaudeRoute,
    /// When the other Claude route takes over a refused request (#549):
    /// both off until the user turns one on.
    pub claude_switches: crate::ClaudeRouteSwitches,
    /// Who writes Bardo's text (#570, ADR-0061 §2): Claude until the user
    /// picks another in Settings › Who does the work.
    pub text_provider: crate::TextProvider,
    /// The main model the user picked for the text provider, as saved;
    /// empty for the provider's default. Read through the provider's own
    /// catalog, which maps a retired model to its replacement.
    pub text_model: String,
    /// Who does the AI checks (#787, ADR-0061 point 13): the writer until
    /// the user picks another.
    pub checker: crate::Checker,
    /// Who writes and corrects scene code (#741, ADR-0066): *Same as text*
    /// (`None`), the text model in force for the video, or this one.
    pub scene_writing: Option<crate::TextModelRef>,
    /// Who researches on the web (#570): Claude until the user picks
    /// another; never changed by the text provider.
    pub research_provider: crate::ResearchProvider,
    /// Who writes down what a recording says (#574): ElevenLabs until the
    /// user picks Google.
    pub transcription_provider: crate::TranscriptionProvider,
    /// The model ElevenLabs' voices read narration with (#732):
    /// Multilingual v2 until the user picks Eleven v4.
    pub narration_model: crate::NarrationModel,
    /// Who analyses a reference video's file (#588): Google until the
    /// user picks OpenAI. Links stay with Google whatever it says.
    pub video_analysis_provider: crate::VideoAnalysisProvider,
    /// Whether Bardo may use the ChatGPT plan while it works on its own
    /// (#571, ADR-0061 §4): the express consent OpenAI's terms ask for
    /// background use. Off until the user turns it on.
    pub chatgpt_plan_on_its_own: bool,
    /// The Antigravity command line file the user chose for the Google AI
    /// plan (#577, ADR-0061): it wins over the installations Bardo finds.
    /// None until they choose one, and again once they ask to use the one
    /// found.
    pub antigravity_path: Option<std::path::PathBuf>,
    /// When the user ticked *I read this and want Bardo to use my Google
    /// AI plan* (#577); None until they tick it, and again once they
    /// untick it. The route cannot be chosen without it.
    pub google_plan_terms_at: Option<std::time::SystemTime>,
    /// Which route OpenAI's text takes first (#572, ADR-0061 §5): the API
    /// key until the user picks the ChatGPT plan. Read only while the
    /// ChatGPT plan's route is built switched on.
    pub openai_route: crate::ClaudeRoute,
    /// When the other OpenAI route takes over a refused request (#572):
    /// both off until the user turns one on.
    pub openai_switches: crate::ClaudeRouteSwitches,
    /// Which way Google's text goes first (#578): the Gemini key until
    /// the user picks the Google AI plan.
    pub google_route: crate::ClaudeRoute,
    /// When the other Google route takes over a refused request: both off
    /// until the user turns them on.
    pub google_switches: crate::ClaudeRouteSwitches,
    /// The picture model every picture is drawn with unless its video's
    /// channel names its own (#573, ADR-0061 §8); `None` for the catalog's
    /// default. Read through [`crate::picture_model_in_force`].
    pub picture_model: Option<crate::ImageModelRef>,
    /// Whether a video may be made with models of its own (#607): on until
    /// the user turns it off, and then every video is made with its
    /// channel's. What a video picked is kept for when it is on again.
    pub models_per_video: bool,
    /// Which motion guide renderers are on and which draws by default
    /// (#624): both on, Rust by default, until the user changes them in
    /// Settings › Motion guides.
    pub guide_renderers: crate::GuideRendererSettings,
    /// Which indexes of primary sources a dossier's research looks up
    /// for leads before each pass (#672, ADR-0063): both on, which only
    /// counts once a Firecrawl key is saved. Settings › Dossier.
    pub index_leads: crate::IndexSwitches,
    /// The privacy policy the user accepted before Bardo used YouTube
    /// (ADR-0012); none until they do.
    pub privacy: Option<PrivacyConsent>,
}

impl UserProfile {
    pub fn new(ui_language: UiLanguage) -> Self {
        Self {
            id: ProfileId::new(),
            ui_language,
            ui_theme: UiThemePreference::default(),
            ui_style: UiStyle::default(),
            scenes_view: ScenesView::default(),
            ui_accent: Accent::default(),
            ui_density: Density::default(),
            ui_size: InterfaceSize::default(),
            ui_sidebar: SidebarMode::default(),
            start_screen: StartScreen::default(),
            metrics_sync: MetricsSyncOnStart::default(),
            cut_suggestion_floor: DEFAULT_CUT_FLOOR,
            decision_engine: DecisionEngineId::default(),
            offer_screen_tours: true,
            first_steps_skipped: false,
            background_agent: false,
            auto_backup: true,
            update_check: true,
            video_summary: true,
            chat_placement: ChatPlacement::default(),
            analysis_limit: AnalysisLimit::default(),
            help_model: HelpModel::default(),
            research_depth: crate::ResearchDepth::default(),
            allow_share_alike: false,
            media_review_model: crate::ReviewModel::default(),
            picture_review_model: crate::ReviewModel::Main,
            reuse_threshold: crate::ReuseThreshold::default(),
            variety_threshold: crate::VarietyThreshold::default(),
            variety_look_back: crate::LookBack::default(),
            still_limits: crate::StillLimits::default(),
            excerpt_limits: crate::ExcerptLimits::default(),
            claude_code_path: None,
            claude_route: crate::ClaudeRoute::ApiKey,
            claude_switches: crate::ClaudeRouteSwitches::default(),
            text_provider: crate::TextProvider::Claude,
            text_model: String::new(),
            checker: crate::Checker::SameAsWriter,
            scene_writing: None,
            research_provider: crate::ResearchProvider::Claude,
            transcription_provider: crate::TranscriptionProvider::ElevenLabs,
            narration_model: crate::NarrationModel::MultilingualV2,
            video_analysis_provider: crate::VideoAnalysisProvider::Google,
            chatgpt_plan_on_its_own: false,
            antigravity_path: None,
            google_plan_terms_at: None,
            openai_route: crate::ClaudeRoute::ApiKey,
            openai_switches: crate::ClaudeRouteSwitches::default(),
            google_route: crate::ClaudeRoute::ApiKey,
            google_switches: crate::ClaudeRouteSwitches::default(),
            picture_model: None,
            models_per_video: true,
            guide_renderers: crate::GuideRendererSettings::default(),
            index_leads: crate::IndexSwitches::default(),
            privacy: None,
        }
    }

    /// Whether the user accepted the current privacy policy, so Bardo may
    /// use YouTube.
    pub fn accepted_privacy(&self) -> bool {
        self.privacy.is_some_and(|consent| consent.is_current())
    }
}

/// Persistence port for user profiles.
pub trait ProfileRepository {
    /// The profile the app starts with, if one was created before.
    fn load_default(&self) -> Result<Option<UserProfile>, RepositoryError>;

    /// Inserts or updates the profile.
    fn save(&self, profile: &UserProfile) -> Result<(), RepositoryError>;
}

/// One storage adapter can serve several ports through a shared handle.
impl<T: ProfileRepository + ?Sized> ProfileRepository for Arc<T> {
    fn load_default(&self) -> Result<Option<UserProfile>, RepositoryError> {
        (**self).load_default()
    }

    fn save(&self, profile: &UserProfile) -> Result<(), RepositoryError> {
        (**self).save(profile)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_tags_round_trip() {
        for language in UiLanguage::ALL {
            assert_eq!(language.tag().parse::<UiLanguage>(), Ok(language));
        }
    }

    #[test]
    fn language_parsing_ignores_case() {
        assert_eq!("PT-br".parse::<UiLanguage>(), Ok(UiLanguage::PtBr));
    }

    #[test]
    fn unknown_language_is_rejected() {
        assert_eq!(
            "fr-FR".parse::<UiLanguage>(),
            Err(UnsupportedLanguage("fr-FR".into()))
        );
    }

    #[test]
    fn new_profiles_get_distinct_ids() {
        let a = UserProfile::new(UiLanguage::EnUs);
        let b = UserProfile::new(UiLanguage::EnUs);
        assert_ne!(a.id, b.id);
    }
}
