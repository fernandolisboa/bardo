//! Cost and budget use cases (PRD stories 39, 51-55): every paid provider
//! call records what it cost, priced from the rate table unless the
//! provider reported it; the costs screen adds spend up per provider,
//! channel and video for a month; each paid provider can have a monthly
//! budget.
//!
//! Before a generation starts, `app` estimates it and checks the budgets of
//! the providers it calls: from 80% the screens warn, and a job that would
//! reach 100% (or starts past it) needs the user's confirmation instead of
//! starting.
//!
//! The rate table is data: the built-in prices in `data/rates.toml`, with
//! the user's changes on top.

use std::borrow::Cow;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use bardo_domain::{
    Budget, BudgetLevel, Budgets, ChannelId, Cost, CostPurpose, CostRecord, CostRecordId,
    CostRepository, JobId, KeyPayer, Meter, Metered, Money, MoneyError, Month, ProfileId,
    ProjectColor, ProjectId, Provider, ProviderFailure, ProviderFailureKind, Rate, RateFieldError,
    RateTable, RepositoryError, Spend, TextRequest, ThemeRepository, VideoProjectId,
};

use crate::{Bardo, BudgetStanding, ProjectFilter, Text};

/// The built-in prices.
const DEFAULT_RATES: &str = include_str!("../data/rates.toml");

/// Samples an estimate averages, when there are any.
const ESTIMATE_SAMPLES: usize = 5;

/// About four characters make a token in the languages Bardo writes.
pub(crate) const CHARS_PER_TOKEN: u64 = 4;

/// Parses a rate file: `[provider."model"]` tables of `meter = "price"`.
fn parse_rates(text: &str) -> Result<Vec<Rate>, String> {
    let table: toml::Table = text.parse().map_err(|e| format!("{e}"))?;
    let mut rates = Vec::new();
    for (provider, models) in &table {
        let provider: Provider = provider.parse().map_err(|e| format!("{e}"))?;
        let models = models
            .as_table()
            .ok_or_else(|| format!("{provider}: expected a table of models"))?;
        for (model, meters) in models {
            let meters = meters
                .as_table()
                .ok_or_else(|| format!("{provider}.{model}: expected a table of meters"))?;
            for (meter, price) in meters {
                let meter: Meter = meter.parse().map_err(|e| format!("{e}"))?;
                let price = price
                    .as_str()
                    .ok_or_else(|| format!("{provider}.{model}.{meter:?}: price must be text"))?;
                rates.push(
                    Rate::new(provider, model, meter, price)
                        .map_err(|e| format!("{provider}.{model}.{meter:?}: {e}"))?,
                );
            }
        }
    }
    Ok(rates)
}

/// Prices for the models of the test providers (`fake...`), so a test's
/// job is priced like a real one: a model without a rate asks before it
/// runs (#268), which is tested with models of its own.
#[cfg(test)]
const TEST_RATES: &str = r#"
[higgsfield."fake"]
video_seconds = "0.05"

[higgsfield."fake/range-draft"]
video_seconds = "0.01"

[higgsfield."fake/upscale"]
video_seconds = "0.02"

[higgsfield-plan."fake"]
video_seconds = "0.05"

[byteplus."fake"]
video_seconds = "0.05"
output_tokens = "0.10"

[kling."fake"]
video_seconds = "0.05"

[gemini."fake"]
video_seconds = "0.05"
"#;

/// The built-in rates, read once.
pub(crate) fn default_rates() -> &'static [Rate] {
    static RATES: OnceLock<Vec<Rate>> = OnceLock::new();
    RATES.get_or_init(|| {
        #[allow(unused_mut)]
        let mut rates = parse_rates(DEFAULT_RATES).expect("the built-in rates are valid");
        #[cfg(test)]
        rates.extend(parse_rates(TEST_RATES).expect("the test rates are valid"));
        rates
    })
}

/// What a planned generation would spend with one provider, and where that
/// leaves the provider's budget this month.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderEstimate {
    pub provider: Provider,
    /// `None` when no rate covers the model it would call.
    pub amount: Option<Money>,
    /// Spent with the provider this month, before the job.
    pub spent: Money,
    pub budget: Option<Money>,
    /// Where the budget stands once the job runs; `None` without one.
    pub level: Option<BudgetLevel>,
    /// Whose key would pay, so whose budget `spent` and `budget` are: the
    /// app's, or the project's own (#343).
    pub paid_by: KeyPayer,
    /// Whether some of its calls is priced at the most it may cost (an
    /// extended clip, #494): the amount is then said as *up to*.
    pub at_most: bool,
}

/// What a planned generation would spend, per provider it calls.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SpendEstimate {
    pub providers: Vec<ProviderEstimate>,
    /// Set when the job would take its video past the video's cap.
    pub cap: Option<CapReached>,
    /// The models it would call that no rate covers, each once: what they
    /// cost is unknown, so the amounts leave them out.
    pub unpriced: Vec<(Provider, String)>,
}

/// A job that would take its video's spend past the video's cap (#248).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapReached {
    pub cap: Money,
    /// What the video cost so far.
    pub spent: Money,
    /// What this job adds to it: of a batch, this video's own part.
    pub step: Money,
    /// What the video would still cost in its production mode besides this
    /// job, at the usual figures.
    pub rest: Money,
    /// The job is a batch's, and this is one of its videos.
    pub one_of_several: bool,
}

impl SpendEstimate {
    /// The priced part of the estimate.
    pub fn total(&self) -> Money {
        self.providers
            .iter()
            .filter_map(|provider| provider.amount)
            .sum()
    }

    /// The same estimate, said as the most each provider may charge: for
    /// the question behind a button that already says *at most*.
    #[must_use]
    pub(crate) fn at_its_most(mut self) -> Self {
        for provider in &mut self.providers {
            provider.at_most = true;
        }
        self
    }

    /// Whether the total is the most it may be, not what it usually is.
    pub fn at_most(&self) -> bool {
        self.providers.iter().any(|provider| provider.at_most)
    }

    /// Whether some call has no rate, so the total is short.
    pub fn is_partial(&self) -> bool {
        self.providers
            .iter()
            .any(|provider| provider.amount.is_none())
    }

    /// Whether it takes a video that cost `spent` past `cap`. What adds
    /// nothing does not, however far past the video is: a plan pays for it
    /// (#978). A call with no known price may add something.
    pub(crate) fn passes(&self, spent: Money, cap: Money) -> bool {
        let total = self.total();
        (!total.is_zero() || self.is_partial()) && spent.saturating_add(total) > cap
    }

    /// The worst budget level among the providers it calls.
    pub fn level(&self) -> BudgetLevel {
        self.providers
            .iter()
            .filter_map(|provider| provider.level)
            .max()
            .unwrap_or(BudgetLevel::Under)
    }

    /// Whether the job asks before it starts: it would reach a provider's
    /// budget or pass its video's cap, or some call of it has no rate, so
    /// what it costs is unknown (#268).
    pub fn asks(&self) -> bool {
        self.level() == BudgetLevel::Reached || self.cap.is_some() || self.is_partial()
    }

    /// The providers whose budget the job would reach or has reached.
    pub fn over_budget(&self) -> impl Iterator<Item = &ProviderEstimate> {
        self.providers
            .iter()
            .filter(|provider| provider.level == Some(BudgetLevel::Reached))
    }

    /// The providers whose budget the job would take to 80% or more but
    /// not to 100%.
    pub fn near_budget(&self) -> impl Iterator<Item = &ProviderEstimate> {
        self.providers
            .iter()
            .filter(|provider| provider.level == Some(BudgetLevel::Warning))
    }
}

/// Whether the user confirmed starting a job past a budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetConsent {
    /// Start only within budget; past it, return the estimate so the
    /// screen can ask.
    Ask,
    /// The user saw the estimate and chose to go over.
    Confirmed,
}

/// Whether a text call writes or checks what was written (#787): who it
/// goes to, its key, its price and its record all follow from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    /// The writer's: the text model in force for the video.
    Writes,
    /// The checker's.
    Checks,
}

impl Role {
    /// What a call for `purpose` does, when nobody says otherwise.
    fn of(purpose: CostPurpose) -> Self {
        match purpose {
            CostPurpose::DossierCheck
            | CostPurpose::ClaimsCheck
            | CostPurpose::MediaReview
            | CostPurpose::ScriptReview
            | CostPurpose::PictureReview
            | CostPurpose::ClipReview
            | CostPurpose::ScenePlanReview
            | CostPurpose::DossierReview
            | CostPurpose::PostTextsReview => Role::Checks,
            _ => Role::Writes,
        }
    }
}

/// One kind of paid call a generation makes, `calls` times.
#[derive(Debug, Clone)]
pub(crate) struct PlannedCall {
    pub(crate) provider: Provider,
    /// The model the adapter calls.
    pub(crate) model: Cow<'static, str>,
    pub(crate) purpose: CostPurpose,
    pub(crate) calls: u64,
    pub(crate) role: Role,
    /// Characters of instructions and prompt, when known before the job.
    pub(crate) prompt_chars: Option<usize>,
    /// Characters read aloud, when known before the job.
    pub(crate) characters: Option<usize>,
    /// Seconds of video, when known before the job.
    pub(crate) video_seconds: Option<u32>,
    /// Seconds of audio, when known before the job.
    pub(crate) audio_seconds: Option<u64>,
    /// Output tokens, when known before the job (a take model billed by
    /// its video's tokens, a scene plan sized from its narration).
    pub(crate) output_tokens: Option<u64>,
    /// The most one call can use, when its request sets limits (a web
    /// research): estimates then show this in place of what such calls
    /// usually use.
    pub(crate) ceiling: Option<Metered>,
    /// Whether nothing the call uses can pass its ceiling (an analysis of
    /// a video of known length): what a lost answer is recorded as is
    /// then held to the ceiling too.
    pub(crate) limited: bool,
    /// Input tokens of the pictures it sends, on top of its prompt's
    /// characters (the media review's thumbnails, #441).
    pub(crate) picture_tokens: u64,
    /// Whether its request carries pictures, which the Google AI plan does
    /// not take (#788): planned and priced on the Gemini key when the
    /// user's switch sends it there.
    pub(crate) pictured: bool,
    /// A web research: it stays on the Claude API key whatever the Claude
    /// route says (#550).
    pub(crate) on_the_web: bool,
    /// Whether its seconds of video are the most the provider may bill,
    /// not what such a call usually costs (an extended clip, #494).
    pub(crate) at_most: bool,
}

impl PlannedCall {
    pub(crate) fn new(provider: Provider, purpose: CostPurpose, calls: u64) -> Self {
        let model = match provider {
            Provider::Claude | Provider::ClaudePlan => bardo_ai::claude::MODEL,
            Provider::OpenAi | Provider::ChatGptPlan => bardo_ai::openai::MODEL,
            Provider::ElevenLabs => bardo_domain::NarrationModel::MultilingualV2.code(),
            Provider::Gemini => bardo_ai::gemini::IMAGE_MODEL,
            Provider::GooglePlan => bardo_ai::gemini_text::MAIN_MODELS[0],
            Provider::TypeSafe => bardo_ai::jev::MODEL,
            Provider::Higgsfield => bardo_ai::higgsfield::DEFAULT_MODEL,
            Provider::HiggsfieldPlan => bardo_ai::higgsfield_plan::DEFAULT_MODEL,
            Provider::Kling => bardo_ai::kling::DEFAULT_MODEL,
            Provider::BytePlus => bardo_ai::byteplus::MODEL,
            // Quota or free lookups, under no model.
            Provider::YouTubeData | Provider::Firecrawl => "",
            Provider::X => bardo_domain::X_POST,
        };
        Self {
            provider,
            model: Cow::Borrowed(model),
            purpose,
            calls,
            role: Role::of(purpose),
            prompt_chars: None,
            characters: None,
            video_seconds: None,
            audio_seconds: None,
            output_tokens: None,
            ceiling: None,
            limited: false,
            picture_tokens: 0,
            pictured: false,
            on_the_web: false,
            at_most: false,
        }
    }

    /// A web research call: the Claude API key pays it on either route.
    pub(crate) fn on_the_web(mut self) -> Self {
        self.on_the_web = true;
        self
    }

    /// The one call to Claude that answers `request`. Pictures are input
    /// too, and their size in tokens is not known from the text, so a
    /// request with pictures keeps the usual input of its purpose.
    pub(crate) fn text(purpose: CostPurpose, request: &TextRequest) -> Self {
        let call = Self::new(Provider::Claude, purpose, 1);
        if request.images.is_empty() {
            call.with_prompt(&request.instructions, &request.prompt)
        } else {
            call
        }
    }

    /// The checker's, for a purpose that both writes and checks (#788).
    pub(crate) fn by_the_checker(mut self) -> Self {
        self.role = Role::Checks;
        self
    }

    /// Its request carries pictures.
    pub(crate) fn pictured(mut self) -> Self {
        self.pictured = true;
        self
    }

    /// For providers whose model the user picks.
    pub(crate) fn with_model(mut self, model: &str) -> Self {
        self.model = Cow::Owned(model.to_owned());
        self
    }

    pub(crate) fn with_video_seconds(mut self, seconds: u32) -> Self {
        self.video_seconds = Some(seconds);
        self
    }

    /// Its price is the most it may cost.
    pub(crate) fn at_most(mut self, at_most: bool) -> Self {
        self.at_most = at_most;
        self
    }

    pub(crate) fn with_output_tokens(mut self, tokens: u64) -> Self {
        self.output_tokens = Some(tokens);
        self
    }

    /// Estimates the call at `most`, the most its request allows. What a
    /// lost answer is recorded as stays what such calls usually use.
    pub(crate) fn with_ceiling(mut self, most: Metered) -> Self {
        self.ceiling = Some(most);
        self
    }

    /// `with_ceiling` for a call that cannot use more than `most`
    /// whatever happens: a lost answer is never recorded above it, so the
    /// estimate shown is never under what is recorded.
    pub(crate) fn with_limit(mut self, most: Metered) -> Self {
        self.ceiling = Some(most);
        self.limited = true;
        self
    }

    pub(crate) fn with_audio_seconds(mut self, seconds: u64) -> Self {
        self.audio_seconds = Some(seconds);
        self
    }

    pub(crate) fn with_prompt(mut self, instructions: &str, prompt: &str) -> Self {
        self.prompt_chars = Some(instructions.chars().count() + prompt.chars().count());
        self
    }

    /// Adds `tokens` of pictures to what the call sends.
    pub(crate) fn with_picture_tokens(mut self, tokens: u64) -> Self {
        self.picture_tokens = tokens;
        self
    }

    pub(crate) fn with_characters(mut self, characters: usize) -> Self {
        self.characters = Some(characters);
        self
    }

    /// `usage` of one call, with what is known before the call in place
    /// of what was guessed.
    fn known(&self, mut usage: Metered) -> Metered {
        if let Some(chars) = self.prompt_chars {
            usage.input_tokens = (chars as u64).div_ceil(CHARS_PER_TOKEN) + self.picture_tokens;
        }
        if let Some(characters) = self.characters {
            usage.characters = characters as u64;
        }
        if let Some(seconds) = self.video_seconds {
            usage.video_seconds = u64::from(seconds);
        }
        if let Some(seconds) = self.audio_seconds {
            usage.audio_seconds = seconds;
        }
        if let Some(tokens) = self.output_tokens {
            usage.output_tokens = tokens;
        }
        if let (true, Some(most)) = (self.limited, self.ceiling) {
            usage.input_tokens = usage.input_tokens.min(most.input_tokens);
            usage.output_tokens = usage.output_tokens.min(most.output_tokens);
        }
        usage
    }
}

/// What one call of `purpose` to `provider` uses before Bardo has seen
/// any.
fn first_guess(purpose: CostPurpose, provider: Provider, model: &str) -> Metered {
    // A picture drawn with another model than the default uses that
    // model's own tokens (#573); the default's guesses stay below.
    if crate::pictures::is_picture(purpose, provider)
        && purpose != CostPurpose::PoseSheet
        && model != bardo_ai::gemini::IMAGE_MODEL
    {
        return crate::pictures::first_picture(provider, model);
    }
    let tokens = |input_tokens, output_tokens| Metered {
        input_tokens,
        output_tokens,
        ..Metered::default()
    };
    match purpose {
        // Ten ideas as JSON, each with its first line, with some reasoning;
        // up to 40 past videos in the request once the channel has history.
        CostPurpose::ThemeIdeas => tokens(2_600, 3_400),
        // Ten themes, four questions each (five, with up to 40 past videos
        // in the state, once the channel has history).
        CostPurpose::ThemeRanking => tokens(2_600, 0),
        // Written with more thought (#258): the thinking is billed as
        // output.
        CostPurpose::Script => tokens(1_300, 8_000),
        // A Google voice's text, audio and hearing are all known before the
        // call (#575): `narration_calls` sets them.
        CostPurpose::Narration | CostPurpose::VoiceSample if provider == Provider::Gemini => {
            Metered::default()
        }
        CostPurpose::Narration => Metered::characters(5_000),
        // The story, the cast, the places and every scene, thought through.
        CostPurpose::ScenePlan => tokens(3_500, 12_000),
        // A 2K image, thought through before it is drawn.
        CostPurpose::SceneImage => Metered {
            input_tokens: 40,
            output_tokens: 1_000,
            image_tokens: 1_680,
            ..Metered::default()
        },
        CostPurpose::SceneClip => Metered::video_seconds(5),
        // A clip edit is as long as the clip it edits.
        CostPurpose::ClipEdit => Metered::video_seconds(5),
        // A draft and its final are as long as the scene's clip.
        CostPurpose::ClipDraft | CostPurpose::ClipFinal => Metered::video_seconds(5),
        // The shortest a bridge is asked for.
        CostPurpose::BridgeClip => Metered::video_seconds(3),
        // A ten-minute recording.
        CostPurpose::NarrationAlignment
        | CostPurpose::ScriptCheck
        | CostPurpose::NarrationReview
        | CostPurpose::VoiceChange
        | CostPurpose::VoiceIsolation => Metered::audio_seconds(600),
        // A highlight; every estimate counts the sound itself.
        CostPurpose::Dubbing => Metered::audio_seconds(60),
        // The script in, a short paragraph out.
        CostPurpose::MusicPrompt => tokens(2_500, 250),
        // Lyria bills per track whatever its length (#574).
        CostPurpose::Music if provider == Provider::Gemini => Metered::tracks(1),
        // Music for a ten-minute narration, the longest a track is.
        CostPurpose::Music => Metered::audio_seconds(600),
        // A post per network for a script of a few minutes.
        CostPurpose::Metadata => tokens(2_500, 1_200),
        // A long video's script and its three titles, one question.
        CostPurpose::TitlePick => tokens(2_500, 0),
        // A stretch of script and two questions per point in it.
        CostPurpose::CutSuggestions => tokens(4_000, 0),
        // The default sample sentence.
        CostPurpose::VoiceSample => Metered::characters(80),
        CostPurpose::Post => Metered::posts(1),
        // The script in, a few words and a paragraph of prompt out.
        CostPurpose::Thumbnail => tokens(2_500, 300),
        // A 2K image, as a scene's.
        CostPurpose::ThumbnailImage | CostPurpose::ShotBackdrop | CostPurpose::WorldPicture => {
            Metered {
                input_tokens: 40,
                output_tokens: 1_000,
                image_tokens: 1_680,
                ..Metered::default()
            }
        }
        CostPurpose::PoseSheet => crate::pictures::first_figure(provider),
        // The narration's sentences in, a dozen short titles out.
        CostPurpose::Chapters => tokens(4_000, 600),
        // Claude writes a paragraph of prompt; the image provider draws it
        // at 2K, as a scene's.
        // The take's words and one frame of its control video in, a
        // paragraph of prompt out.
        CostPurpose::TakePrompt => tokens(2_500, 500),
        // ModelArk bills the video's tokens, which each estimate counts
        // from the take itself.
        CostPurpose::TakeDraft | CostPurpose::TakeFinal | CostPurpose::TakeTest
            if provider == Provider::BytePlus =>
        {
            Metered::default()
        }
        // A 30-second take, the longest one.
        CostPurpose::TakeDraft | CostPurpose::TakeFinal => Metered::video_seconds(30),
        // Five seconds at most.
        CostPurpose::TakeTest => Metered::video_seconds(5),
        // A product page and a few searches: the instructions, the brief
        // and the pictures in, about 60,000 tokens of pages and results
        // held in the provider's cache and read again at each of some ten
        // steps, and the notes with the thought between steps out. The
        // first real research replaces this.
        CostPurpose::ProductResearch => Metered {
            input_tokens: 3_000,
            output_tokens: 5_000,
            searches: 5,
            cache_write_tokens: 60_000,
            cache_read_tokens: 250_000,
            ..Metered::default()
        },
        // One pass of a dossier's research (#436): the topic and the focus
        // in, a few searches and pages held in the provider's cache and
        // read again at each step, the pass's notes out. Planning the
        // questions is recorded under this purpose too. The first real
        // pass replaces this.
        CostPurpose::DossierResearch => Metered {
            input_tokens: 2_000,
            output_tokens: 3_000,
            searches: 4,
            cache_write_tokens: 40_000,
            cache_read_tokens: 150_000,
            ..Metered::default()
        },
        // Every pass's notes and the pages they read in, the entries as
        // JSON out.
        CostPurpose::DossierWriting => tokens(20_000, 10_000),
        // The topic and the confirmed entries in, the bible as JSON out.
        CostPurpose::StoryBible => tokens(6_000, 6_000),
        // The confirmed entries and a script in, a statement per sentence
        // as JSON out (#438).
        CostPurpose::DossierCheck => tokens(6_000, 2_000),
        // A script of about ten minutes in, a short list of findings as
        // JSON out, with the thought before it (#790).
        CostPurpose::ScriptReview => tokens(3_500, 3_000),
        // Six pictures (about 780 tokens each at 1,024 × 576) with their
        // scenes and a portrait or two in, a short list of findings as
        // JSON out (#791).
        CostPurpose::PictureReview => tokens(7_500, 1_500),
        // Forty scenes with their narration, prompts, characters and places
        // in, a short list of findings as JSON out (#793).
        CostPurpose::ScenePlanReview => tokens(8_500, 3_000),
        // Four clips, five frames of each and the picture it started from
        // (about 780 tokens each at 1,024 × 576) with the motions asked
        // for in, a short list of findings as JSON out (#792).
        CostPurpose::ClipReview => tokens(20_500, 1_200),
        // The notes of a research's passes and the entries it wrote in, a
        // line for each with something wrong as JSON out (#794).
        CostPurpose::DossierReview => tokens(30_000, 4_000),
        // The script, each network's texts and the thumbnail in, a short
        // list of findings as JSON out (#796).
        CostPurpose::PostTextsReview => tokens(2_000, 1_100),
        // Twelve thumbnails (about 270 tokens each at 512 × 384) with the
        // terms and names in, a review per thumbnail as JSON out (#441).
        CostPurpose::MediaReview => tokens(5_000, 2_500),
        // The brief and the notes in, the sheet as JSON out.
        CostPurpose::ProductSheet => tokens(9_000, 4_000),
        // A ten minute excerpt at about 100 tokens a second, and the
        // analysis as JSON out. The first real analysis replaces this.
        CostPurpose::StyleAnalysis => tokens(60_000, 4_000),
        // An hour of a long video's sound; every estimate counts the
        // sound itself.
        CostPurpose::SourceReading => Metered::audio_seconds(60 * 60),
        // An hour of talk in numbered sentences in, a dozen highlights as
        // JSON out. The first real search replaces this.
        CostPurpose::HighlightFinding => tokens(20_000, 3_000),
        // Five highlights of a minute, four questions each.
        CostPurpose::HighlightRanking => tokens(3_000, 0),
        // What a highlight says in, two sentences out.
        CostPurpose::NarratedPart => tokens(1_200, 300),
        // The sentences of a minute of talk in, the same out as JSON.
        CostPurpose::CaptionTranslation => tokens(900, 900),
        // The analyses of a style in, its six sections, render line and
        // suggested settings as JSON out (#385). The first real writing
        // replaces this.
        CostPurpose::StyleWriting => tokens(8_000, 3_000),
        // The sheet's claims, the channel and the frameworks in, five
        // angles as JSON out.
        CostPurpose::AdAngles => tokens(2_000, 2_000),
        // Five angles, three questions each.
        CostPurpose::AdAngleRanking => tokens(1_500, 0),
        // The brief's claims and a short script in, a statement per
        // sentence as JSON out.
        CostPurpose::ClaimsCheck => tokens(1_200, 700),
        // The brief in, one prompt out; then one drawing in a tall frame.
        // The scene, the chat's last messages and the scene's image (about
        // 1,600 tokens once Claude scales it) in, a short reply and an
        // instruction and a prompt per option out.
        CostPurpose::SceneChat => tokens(4_500, 700),
        // A guide of a few shots and shapes, written or checked on its
        // contact sheet (#625).
        CostPurpose::MotionGuide => tokens(3_000, 6_000),
        // A call of a custom scene's writing (#741): a page, or a verdict
        // on six frames of it. Each call says its own size.
        CostPurpose::CustomScenes => tokens(13_000, 5_000),
        // The same of a written 3D scene (#736): a script, or a verdict on
        // three frames of it.
        CostPurpose::ThreeDScenes => tokens(9_000, 6_000),
        // The guide's excerpts, its map, the places and the situation in,
        // a short answer with a little thought out (Ask Bardo, #421). Its
        // estimate is computed from the request instead: this is only what
        // a lost answer is recorded as before Bardo has seen one.
        CostPurpose::Help => tokens(13_000, 1_000),
        CostPurpose::ProductConcept => match provider {
            Provider::Claude => tokens(900, 300),
            _ => Metered {
                input_tokens: 250,
                output_tokens: 1_000,
                image_tokens: 1_680,
                ..Metered::default()
            },
        },
        CostPurpose::PersonaLook => match provider {
            Provider::Claude => tokens(700, 400),
            _ => Metered {
                input_tokens: 300,
                output_tokens: 1_000,
                image_tokens: 1_680,
                ..Metered::default()
            },
        },
    }
}

/// Records paid calls as jobs make them. Shared with the job handlers.
#[derive(Clone)]
pub(crate) struct CostBook {
    pub(crate) owner: ProfileId,
    pub(crate) costs: Arc<dyn CostRepository>,
    /// To find the channel of a video project.
    pub(crate) themes: Arc<dyn ThemeRepository>,
    /// Where paid calls in flight are noted on their jobs, shared by every
    /// clone: set by the first job the queue runs (`paid_calls_sent_once`),
    /// and never for a handler run without a queue, which notes nothing.
    pub(crate) in_flight: Arc<OnceLock<crate::jobs::PaidCallLog>>,
    /// The month's spend as last added up, shared by every clone: a list
    /// of videos asks for it once for each of them.
    pub(crate) spent: Arc<Mutex<Option<MonthSpent>>>,
    /// Which way Claude text goes (#548): with the plan first, a text
    /// call is the plan's, at no charge, and counts against no budget.
    pub(crate) route: crate::claude_route::ClaudeRouteHandle,
}

/// A month's spend, and the mark of what was saved when it was added up
/// ([`CostRepository::unchanged_since`]).
pub(crate) struct MonthSpent {
    month: Month,
    at: (i64, u64),
    spend: Arc<Spend>,
}

/// A paid call noted on its job while it waits for its answer, with what
/// it typically uses, so a run cut short before the answer leaves enough
/// to record it (ADR-0030). Stored on the job as JSON.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct InFlight {
    provider: String,
    model: String,
    purpose: String,
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    image_tokens: u64,
    #[serde(default)]
    characters: u64,
    #[serde(default)]
    video_seconds: u64,
    #[serde(default)]
    audio_seconds: u64,
    #[serde(default)]
    searches: u64,
    #[serde(default)]
    cache_write_tokens: u64,
    #[serde(default)]
    cache_read_tokens: u64,
    #[serde(default)]
    tracks: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    channel: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    project: Option<String>,
    /// The project whose own key the call was sent with (#343); `None`
    /// for the app's key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key_project: Option<String>,
}

impl InFlight {
    fn usage(&self) -> Metered {
        Metered {
            input_tokens: self.input_tokens,
            output_tokens: self.output_tokens,
            image_tokens: self.image_tokens,
            characters: self.characters,
            video_seconds: self.video_seconds,
            audio_seconds: self.audio_seconds,
            posts: 0,
            searches: self.searches,
            cache_write_tokens: self.cache_write_tokens,
            cache_read_tokens: self.cache_read_tokens,
            tracks: self.tracks,
        }
    }
}

/// A paid call noted on its job (`CostBook::paying`): the note is cleared
/// when this is dropped, once the call answered, whatever it answered.
#[must_use = "the note is cleared when this is dropped: keep it for the call"]
pub(crate) struct Paying {
    note: Option<(crate::jobs::PaidCallLog, JobId)>,
}

/// The paid call this thread is about to send, as [`CostBook::paying`]
/// noted it: what the Claude route prices before it moves the request to
/// the key, and the note it corrects when the request moves (#549).
struct Sending {
    call: PlannedCall,
    project: Option<VideoProjectId>,
    /// The note on the job, when one was kept.
    noted: Option<(crate::jobs::PaidCallLog, JobId, InFlight)>,
}

thread_local! {
    static SENDING: std::cell::RefCell<Option<Sending>> = const { std::cell::RefCell::new(None) };
}

/// Corrects the note of the Claude text call this thread is sending: the
/// Claude route moves it to `provider` (#549), so a run cut short before
/// the answer records it where it went. `Err` when the note was not
/// kept (the job is stopping), so the request is not moved.
pub(crate) fn in_flight_moved_to(provider: Provider) -> Result<(), String> {
    SENDING.with(|sending| {
        let mut sending = sending.borrow_mut();
        let Some((log, job, note)) = sending.as_mut().and_then(|s| s.noted.as_mut()) else {
            return Ok(());
        };
        // A text call moves between the key and the plan of its provider:
        // Claude's (#549), OpenAI's (#572) or Google's (#578).
        let text = [
            Provider::Claude.code(),
            Provider::ClaudePlan.code(),
            Provider::OpenAi.code(),
            Provider::ChatGptPlan.code(),
            Provider::Gemini.code(),
            Provider::GooglePlan.code(),
        ];
        if !text.contains(&note.provider.as_str()) || note.provider == provider.code() {
            return Ok(());
        }
        let mut moved = note.clone();
        moved.provider = provider.code().to_owned();
        moved.key_project = crate::project_keys::payer_used(provider)
            .and_then(KeyPayer::project)
            .map(|id| id.to_string());
        let text = serde_json::to_string(&moved).map_err(|error| error.to_string())?;
        log.note(*job, Some(text))
            .map_err(|error| format!("the paid call's note was not kept ({error})"))?;
        *note = moved;
        Ok(())
    })
}

impl Drop for Paying {
    fn drop(&mut self) {
        SENDING.with(|sending| sending.borrow_mut().take());
        if let Some((log, job)) = self.note.take()
            && let Err(error) = log.note(job, None)
        {
            // A run that lost its job, or a closing app: the next run
            // takes the call as lost, which records it once more at worst.
            tracing::debug!(%job, "could not clear a paid call's note: {error}");
        }
    }
}

/// Wraps every handler so that a run finding a paid call an earlier run
/// sent and was cut short on (a close, a crash) fails the job instead of
/// paying for it again, with the call in Costs (ADR-0030).
pub(crate) fn paid_calls_sent_once(
    handlers: std::collections::HashMap<bardo_domain::JobKind, Arc<dyn crate::JobHandler>>,
    costs: &CostBook,
    models: &crate::video_models::ModelsOfVideos,
) -> std::collections::HashMap<bardo_domain::JobKind, Arc<dyn crate::JobHandler>> {
    handlers
        .into_iter()
        .map(|(kind, handler)| {
            let guarded: Arc<dyn crate::JobHandler> = Arc::new(SentOnce {
                handler,
                costs: costs.clone(),
                models: models.clone(),
            });
            (kind, guarded)
        })
        .collect()
}

struct SentOnce {
    handler: Arc<dyn crate::JobHandler>,
    costs: CostBook,
    models: crate::video_models::ModelsOfVideos,
}

impl crate::JobHandler for SentOnce {
    fn run(
        &self,
        payload: &str,
        cx: &mut crate::JobContext,
    ) -> Result<(), bardo_domain::JobFailure> {
        // Every clone of the book, in every handler, notes its paid calls
        // on this queue's jobs. Set here, before any handler runs, so no
        // call goes unnoted.
        let _ = self.costs.in_flight.set(cx.paid_call_log());
        match cx.paid_call() {
            // A run already told to stop ends without a record: its failure
            // is not saved (the queue is closing, or the job is cancelled),
            // the note stays, and the next run would record it again.
            Some(_) if cx.should_stop() => Err(bardo_domain::JobFailure::new(
                bardo_domain::JobFailureKind::Unexpected,
                "stopped before the paid call left by an earlier run was recorded",
            )),
            Some(note) => Err(self.costs.record_cut_short(cx.id(), note)),
            None => {
                // This run's Claude text is one job's (#549): on the
                // route the user asked for it, if they did, and on one
                // route from a switch on. Its failure says which Claude
                // limit stopped it.
                let id = cx.id();
                // Its text is written by the video's text model, as it
                // stands when the run starts (#607). One that does not
                // read stops the job: no other provider writes instead.
                let _writing = self.models.writing_for_job(payload).map_err(|error| {
                    bardo_domain::JobFailure::unexpected(format!(
                        "could not read the video's text model: {error}"
                    ))
                })?;
                let _route =
                    crate::claude_route::for_job(self.costs.route.asked_for(id), cx.by_hand());
                let result = self.handler.run(payload, cx);
                self.costs.route.note_ran_on(id);
                match result {
                    Ok(()) => {
                        self.costs.route.forget(id);
                        Ok(())
                    }
                    Err(failure) => Err(crate::claude_route::job_failure(failure)),
                }
            }
        }
    }

    fn asked_again(&self, external_handle: Option<&str>) -> Option<String> {
        self.handler.asked_again(external_handle)
    }

    fn saved_after_ask(&self, asked: Option<&str>, saved: String) -> String {
        self.handler.saved_after_ask(asked, saved)
    }

    fn undoes_on_cancel(&self, external_handle: Option<&str>) -> bool {
        self.handler.undoes_on_cancel(external_handle)
    }
}

/// A paid call that just answered.
pub(crate) struct PaidCall<'a> {
    pub(crate) provider: Provider,
    pub(crate) model: &'a str,
    pub(crate) purpose: CostPurpose,
    pub(crate) usage: Metered,
    /// The job that made the call; `None` for a call made from a screen
    /// (a voice sample).
    pub(crate) job: Option<JobId>,
    /// What the provider said it charges, when it says; the rate table
    /// prices the call otherwise.
    pub(crate) reported: Option<Money>,
}

impl CostBook {
    /// `call` as it will be sent (#570, #549, #550): a Claude text call
    /// goes to the chosen text provider (a check to the checker, #787), at the model it writes with (its
    /// quick model for a quick-model call); while Claude writes, it is the
    /// Claude plan's when the plan comes first or this thread's job is on
    /// the plan. A web research goes to the chosen research provider, and
    /// stays on Claude's key whatever the Claude route.
    pub(crate) fn routed(&self, call: &PlannedCall) -> PlannedCall {
        use bardo_domain::{ResearchProvider, TextModel, TextProvider};
        let mut call = call.clone();
        if call.provider != Provider::Claude {
            return call;
        }
        // The pages of custom scenes have a writer of their own (#741).
        let _scenes = self.scenes_written(&call);
        let _checking = (call.role == Role::Checks).then(|| self.route.choice.checking());
        let choice = self.route.choice.now();
        if call.on_the_web {
            if choice.research != ResearchProvider::Claude {
                call.provider = choice.research.provider();
                call.model =
                    Cow::Borrowed(crate::text_choice::research_model(choice.research, &choice));
            }
            return call;
        }
        if choice.text != TextProvider::Claude {
            let model = if call.model == bardo_ai::claude::QUICK_MODEL {
                TextModel::Quick
            } else {
                TextModel::Main
            };
            call.provider = choice.text.provider();
            call.model = Cow::Borrowed(crate::text_choice::model_id(
                choice.text,
                &choice.text_model,
                model,
            ));
            // On the ChatGPT plan when the OpenAI route sends it there
            // (#572): no money, at the same model.
            if choice.text == TextProvider::OpenAi
                && self.route.openai_now() == bardo_domain::ClaudeRoute::Plan
            {
                call.provider = Provider::ChatGptPlan;
            }
            // On the Google AI plan when the Google route sends it there
            // (#578): no money, at the same model.
            if choice.text == TextProvider::Google
                && self.route.google.now() == bardo_domain::ClaudeRoute::Plan
                && !(call.pictured && self.route.google.moves_to_key())
            {
                call.provider = Provider::GooglePlan;
            }
            return call;
        }
        if self.route.now() == bardo_domain::ClaudeRoute::Plan {
            call.provider = Provider::ClaudePlan;
        }
        call
    }

    /// Whether `provider` is who answers the text call `call`: the writer,
    /// or the checker for a check (#787).
    pub(crate) fn answered_by(
        &self,
        call: &PlannedCall,
        provider: bardo_domain::TextProvider,
    ) -> bool {
        let _scenes = self.scenes_written(call);
        let _checking = (call.role == Role::Checks).then(|| self.route.choice.checking());
        self.route.choice.text() == provider
    }

    /// Has *Scene writing*'s model stand for a call that writes or checks
    /// the page of a custom scene, or the script of a 3D one.
    fn scenes_written(&self, call: &PlannedCall) -> Option<crate::text_choice::Writing> {
        matches!(
            call.purpose,
            CostPurpose::CustomScenes | CostPurpose::ThreeDScenes
        )
        .then(|| self.route.choice.writing_scenes())
    }

    /// Who writes text now.
    pub(crate) fn text_provider(&self) -> bardo_domain::TextProvider {
        self.route.choice.text()
    }

    /// Who researches on the web now (#570).
    pub(crate) fn research_provider(&self) -> bardo_domain::ResearchProvider {
        self.route.choice.research()
    }

    /// The longest answer the chosen text provider can be asked for (#570).
    pub(crate) fn longest_answer(&self) -> u64 {
        crate::text_choice::longest_answer(self.route.choice.text())
    }

    /// The calls of `calls` that cost money, as the route sends them.
    fn paid_calls(&self, calls: &[PlannedCall]) -> Vec<PlannedCall> {
        calls
            .iter()
            .map(|call| self.routed(call))
            .filter(|call| call.calls > 0 && call.provider.is_paid())
            .collect()
    }

    /// `call` as who does it now would pay for it, to be priced with those
    /// of videos other models work for ([`CostBook::estimate_settled`]);
    /// nothing when it costs no money.
    pub(crate) fn settled(&self, call: &PlannedCall) -> Vec<PlannedCall> {
        self.paid_calls(std::slice::from_ref(call))
    }

    /// Whether the model that checks for the video this thread works for is
    /// sent pictures. The Google AI plan takes none; what it refuses moves
    /// to the Gemini key where the user's switch says so and one is saved.
    pub(crate) fn checker_sees(&self, gemini_key: impl FnOnce() -> bool) -> bool {
        let _checking = self.route.choice.checking();
        self.route.choice.now().text != bardo_domain::TextProvider::Google
            || self.route.google.now() != bardo_domain::ClaudeRoute::Plan
            || (self.route.google.moves_to_key() && gemini_key())
    }

    /// The built-in rates with the user's changes.
    pub(crate) fn rates(&self) -> Result<RateTable, RepositoryError> {
        Ok(RateTable::with_changes(
            default_rates(),
            &self.costs.rate_changes(self.owner)?,
        ))
    }

    /// Records a call made for a channel (and a video project of it).
    /// The money is spent whatever happens next, so a record that cannot
    /// be saved is logged and the job goes on.
    pub(crate) fn record(
        &self,
        call: PaidCall<'_>,
        channel: Option<ChannelId>,
        project: Option<VideoProjectId>,
    ) {
        self.record_as(CostRecordId::new(), call, channel, project);
    }

    /// `record` under an id the caller keeps: recording it again (after a
    /// crash between the call and the caller's own save) changes nothing.
    pub(crate) fn record_as(
        &self,
        id: CostRecordId,
        call: PaidCall<'_>,
        channel: Option<ChannelId>,
        project: Option<VideoProjectId>,
    ) {
        self.record_in(id, call, (channel, project), None, None);
    }

    /// Records a call made for no channel or video but for an item a
    /// project owns (a world picture drawn from the World screen, #337),
    /// under that project; `None` for a global item.
    pub(crate) fn record_for_owner(
        &self,
        call: PaidCall<'_>,
        owner_project: Option<bardo_domain::ProjectId>,
    ) {
        self.record_in(CostRecordId::new(), call, (None, None), owner_project, None);
    }

    /// Records `call`, noting whose key paid: `paid_by` when the caller
    /// knows (a call an earlier run sent), else the key this thread read
    /// for the provider, else the app's.
    fn record_in(
        &self,
        id: CostRecordId,
        call: PaidCall<'_>,
        (channel, project): (Option<ChannelId>, Option<VideoProjectId>),
        owner_project: Option<bardo_domain::ProjectId>,
        paid_by: Option<KeyPayer>,
    ) {
        let paid_by = paid_by
            .or_else(|| crate::project_keys::payer_used(call.provider))
            .unwrap_or_default();
        // Work for no channel or video counts under the project its job
        // runs for (a narrator's look, a product's sheet), like the job.
        let owner_project = owner_project.or_else(|| match (channel, project) {
            (None, None) => crate::project_keys::working_for(),
            _ => None,
        });
        let result = self.rates().and_then(|rates| {
            self.costs.record_cost(&CostRecord {
                id,
                owner: self.owner,
                provider: call.provider,
                model: call.model.to_owned(),
                purpose: call.purpose,
                usage: call.usage,
                cost: Cost::of(
                    call.reported,
                    &rates,
                    call.provider,
                    call.model,
                    &call.usage,
                ),
                channel,
                project,
                job: call.job,
                at: bardo_domain::now(),
                origin: bardo_domain::WorkOrigin {
                    project: owner_project,
                    ..Default::default()
                },
                paid_by,
            })
        });
        if let Err(error) = result {
            tracing::warn!(
                "could not record the cost of a {} call ({}): {error}",
                call.provider,
                call.purpose
            );
        }
    }

    /// Notes `call` on `job` before it is sent, for a video project (or a
    /// channel alone), with what it typically uses: a run cut short before
    /// its answer leaves the note, and the next run records the call and
    /// fails instead of sending it again (`paid_calls_sent_once`). The note
    /// goes when the returned guard is dropped. `Err` when it was not kept,
    /// so the call is not sent: the app is closing, the job was cancelled,
    /// the run lost its job, or storage failed.
    pub(crate) fn paying(
        &self,
        job: JobId,
        call: &PlannedCall,
        channel: Option<ChannelId>,
        project: Option<VideoProjectId>,
    ) -> Result<Paying, bardo_domain::JobFailure> {
        let Some(log) = self.in_flight.get() else {
            SENDING.with(|sending| {
                *sending.borrow_mut() = Some(Sending {
                    call: call.clone(),
                    project,
                    noted: None,
                });
            });
            return Ok(Paying { note: None });
        };
        let planned = call;
        let call = &self.routed(call);
        // The request that follows is the generator's, which reads who
        // stands on this thread: a check must be sent under the checker.
        debug_assert!(
            {
                let sent = self.routed(&PlannedCall {
                    role: Role::Writes,
                    ..planned.clone()
                });
                (sent.provider, &sent.model) == (call.provider, &call.model)
            },
            "a check is noted for one model and sent to another"
        );
        let usage = self.typical(call).unwrap_or_else(|error| {
            tracing::warn!("could not read past costs to note a paid call: {error}");
            call.known(first_guess(call.purpose, call.provider, &call.model))
                .times(call.calls)
        });
        let channel = channel.or_else(|| project.and_then(|project| self.channel_of(project)));
        let note = InFlight {
            provider: call.provider.code().to_owned(),
            model: call.model.to_string(),
            purpose: call.purpose.code().to_owned(),
            input_tokens: usage.input_tokens,
            output_tokens: usage.output_tokens,
            image_tokens: usage.image_tokens,
            characters: usage.characters,
            video_seconds: usage.video_seconds,
            audio_seconds: usage.audio_seconds,
            searches: usage.searches,
            cache_write_tokens: usage.cache_write_tokens,
            cache_read_tokens: usage.cache_read_tokens,
            tracks: usage.tracks,
            channel: channel.map(|id| id.to_string()),
            project: project.map(|id| id.to_string()),
            key_project: crate::project_keys::payer_used(call.provider)
                .and_then(KeyPayer::project)
                .map(|id| id.to_string()),
        };
        let text = serde_json::to_string(&note)
            .map_err(|error| bardo_domain::JobFailure::unexpected(error.to_string()))?;
        log.note(job, Some(text)).map_err(|error| {
            bardo_domain::JobFailure::unexpected(format!(
                "the paid call was not sent: its note was not kept ({error})"
            ))
        })?;
        SENDING.with(|sending| {
            *sending.borrow_mut() = Some(Sending {
                call: planned.clone(),
                project,
                noted: Some((log.clone(), job, note)),
            });
        });
        Ok(Paying {
            note: Some((log.clone(), job)),
        })
    }

    /// `paying` for a call made for a video project, under its channel.
    pub(crate) fn paying_for_project(
        &self,
        job: JobId,
        call: &PlannedCall,
        project: VideoProjectId,
    ) -> Result<Paying, bardo_domain::JobFailure> {
        self.paying(job, call, None, Some(project))
    }

    /// Records the paid call an earlier run of `job` sent and was cut short
    /// on (`note`, from `paying`), as an estimate, and says why the job
    /// fails: the provider may have done and billed the work.
    fn record_cut_short(&self, job: JobId, note: &str) -> bardo_domain::JobFailure {
        let failure = |provider: &str| {
            bardo_domain::JobFailure::new(
                bardo_domain::JobFailureKind::AnswerLost,
                format!("{provider}: Bardo closed before the answer came back"),
            )
        };
        let Ok(note) = serde_json::from_str::<InFlight>(note) else {
            tracing::warn!(%job, "a paid call's note could not be read; nothing recorded");
            return failure("the provider");
        };
        let (Ok(provider), Ok(purpose)) = (
            note.provider.parse::<Provider>(),
            note.purpose.parse::<CostPurpose>(),
        ) else {
            tracing::warn!(%job, "a paid call's note names an unknown provider or purpose");
            return failure(&note.provider);
        };
        let parse = |text: &Option<String>| {
            text.as_deref()
                .and_then(|text| uuid::Uuid::parse_str(text).ok())
        };
        let usage = note.usage();
        if usage != Metered::default() {
            let paid_by = match parse(&note.key_project) {
                Some(project) => KeyPayer::Project(bardo_domain::ProjectId::from(project)),
                None => KeyPayer::App,
            };
            self.record_in(
                CostRecordId::new(),
                PaidCall {
                    provider,
                    model: &note.model,
                    purpose,
                    usage,
                    job: Some(job),
                    reported: None,
                },
                (
                    parse(&note.channel).map(ChannelId::from),
                    parse(&note.project).map(VideoProjectId::from),
                ),
                None,
                Some(paid_by),
            );
        }
        failure(cut_short_name(provider))
    }

    /// `record` for a call made for a video project, under its channel.
    pub(crate) fn record_for_project(&self, call: PaidCall<'_>, project: VideoProjectId) {
        self.record(call, self.channel_of(project), Some(project));
    }

    /// Records, under `id`, a request a provider accepted and bills when
    /// it is made: work in flight counts from now on. Recording the same
    /// id again changes nothing, and `take_back` removes it when the
    /// provider fails the request without billing.
    pub(crate) fn record_request(
        &self,
        id: CostRecordId,
        call: PaidCall<'_>,
        project: VideoProjectId,
    ) {
        self.record_as(id, call, self.channel_of(project), Some(project));
    }

    /// Puts the record of a request right with what its provider says it
    /// billed: `call` for `call.usage` seconds of video. Logged when it
    /// cannot be: the job goes on.
    pub(crate) fn settle_request(&self, id: CostRecordId, call: &PaidCall<'_>) {
        let settled = self.rates().and_then(|rates| {
            let cost = Cost::of(
                call.reported,
                &rates,
                call.provider,
                call.model,
                &call.usage,
            );
            self.costs.settle_cost(id, call.usage.video_seconds, cost)
        });
        if let Err(error) = settled {
            tracing::warn!("could not put the cost record {id} right: {error}");
        }
    }

    /// Takes back the record of a request its provider failed without
    /// billing. Logged when it cannot be: the job goes on.
    pub(crate) fn take_back(&self, id: CostRecordId) {
        if let Err(error) = self.costs.remove_cost(id) {
            tracing::warn!("could not take back the cost record {id}: {error}");
        }
    }

    /// Counts a record made before its project existed on `project` from
    /// now on. Logged when it cannot be: the job goes on.
    pub(crate) fn move_to_project(&self, id: CostRecordId, project: VideoProjectId) {
        if let Err(error) = self.costs.move_cost(id, project) {
            tracing::warn!("could not move the cost record {id} to project {project}: {error}");
        }
    }

    fn channel_of(&self, project: VideoProjectId) -> Option<ChannelId> {
        match self.themes.project(project) {
            Ok(found) => found.and_then(|project| project.channel),
            Err(error) => {
                tracing::warn!("could not find the channel of project {project}: {error}");
                None
            }
        }
    }

    /// Records what a failed call cost although it gave no result
    /// (ADR-0030). When the provider's answer says what it used (an answer
    /// cut at the token limit), that. When the request was sent and its
    /// answer never came, what `call` typically uses, as an estimate: the
    /// provider may have done and billed the work, and a spend that may
    /// have happened counts toward budgets and caps. Any other failure
    /// started nothing and records nothing.
    pub(crate) fn record_failed(
        &self,
        failure: &ProviderFailure,
        call: &PlannedCall,
        job: Option<JobId>,
        channel: Option<ChannelId>,
        project: Option<VideoProjectId>,
    ) {
        // A call another text or research provider took (#570) is
        // recorded there, at its model; the Claude route's own moves are
        // the failure's to say.
        // A failure names the provider that was asked; when the choice
        // changed since, the routed call is another's and is not used.
        let routed = self.routed(call);
        let asked_routed = failure
            .provider
            .is_none_or(|asked| asked == routed.provider);
        let call = if matches!(routed.provider, Provider::Claude | Provider::ClaudePlan)
            || !asked_routed
        {
            call
        } else {
            &routed
        };
        let (model, usage) = match &failure.billed {
            Some(billed) => (billed.model.clone(), billed.usage),
            None if failure.kind == ProviderFailureKind::AnswerLost => {
                let usage = self.typical(call).unwrap_or_else(|error| {
                    tracing::warn!("could not read past costs to estimate a lost answer: {error}");
                    call.known(first_guess(call.purpose, call.provider, &call.model))
                        .times(call.calls)
                });
                (call.model.to_string(), usage)
            }
            // Nothing of this call, but perhaps of the others below.
            None => (String::new(), Metered::default()),
        };
        let provider = failure.provider.unwrap_or(call.provider);
        // The other calls made for the same request (#575), each at its
        // own model.
        let also = failure
            .also_billed
            .iter()
            .map(|billed| (billed.model.clone(), billed.usage));
        for (model, usage) in std::iter::once((model, usage)).chain(also) {
            // An answer that reports no usage says nothing about its cost,
            // and a record of nothing would only pull later estimates down.
            if usage == Metered::default() {
                continue;
            }
            self.record(
                PaidCall {
                    // The Claude plan, for a request the route sent there.
                    provider,
                    model: &model,
                    purpose: call.purpose,
                    usage,
                    job,
                    reported: None,
                },
                channel,
                project,
            );
        }
    }

    /// `record_failed` for a call made for a video project, under its
    /// channel.
    pub(crate) fn record_failed_for_project(
        &self,
        failure: &ProviderFailure,
        call: &PlannedCall,
        job: Option<JobId>,
        project: VideoProjectId,
    ) {
        // Most failures cost nothing: no need to look the channel up.
        if failure.billed.is_none()
            && failure.also_billed.is_empty()
            && failure.kind != ProviderFailureKind::AnswerLost
        {
            return;
        }
        self.record_failed(failure, call, job, self.channel_of(project), Some(project));
    }

    /// What `call` would use, from the last calls for the same purpose or
    /// a first guess, with what is known before the job in place.
    pub(crate) fn typical(&self, call: &PlannedCall) -> Result<Metered, RepositoryError> {
        self.typical_at(call, &self.rates()?)
    }

    /// `typical` under `rates`. A past call that used something the
    /// call's model has no rate for (another model of the provider, billed
    /// another way) says nothing about this one and is left out: counted
    /// in, it would leave a model that has a rate without a price.
    fn typical_at(
        &self,
        call: &PlannedCall,
        rates: &RateTable,
    ) -> Result<Metered, RepositoryError> {
        let guess = first_guess(call.purpose, call.provider, &call.model);
        let samples: Vec<Metered> = self
            .costs
            .recent_costs(self.owner, call.purpose, ESTIMATE_SAMPLES)?
            .into_iter()
            .filter(|record| record.provider == call.provider)
            // A picture model's pictures say nothing of another's (#573).
            .filter(|record| {
                !crate::pictures::is_picture(call.purpose, call.provider)
                    || crate::pictures::same_picture_model(&record.model, &call.model)
            })
            .map(|record| record.usage)
            .filter(|usage| rates.price(call.provider, &call.model, usage).is_some())
            // A picture the provider declined was billed for its words
            // alone: it says nothing of what one that is drawn costs.
            .filter(|usage| {
                usage.image_tokens > 0
                    || guess.image_tokens == 0
                    || !crate::pictures::is_picture(call.purpose, call.provider)
            })
            .collect();
        let mut usage = Metered::mean(&samples).unwrap_or(guess);
        if call.purpose == CostPurpose::PoseSheet {
            // A first pose drawn from words alone says nothing of what the
            // picture sent with every other one takes (#828).
            usage.input_tokens = usage.input_tokens.max(guess.input_tokens);
        }
        Ok(call.known(usage).times(call.calls))
    }

    /// Spend with each provider in `month`.
    fn month_spend(&self, month: Month) -> Result<Arc<Spend>, RepositoryError> {
        // Marked before it is read: a write in between is added up again.
        let at = self.costs.unchanged_since();
        let mut spent = self.spent.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = spent.as_ref()
            && known.month == month
            && Some(known.at) == at
        {
            return Ok(known.spend.clone());
        }
        let spend = Arc::new(Spend::of(&self.month_records(month)?));
        *spent = at.map(|at| MonthSpent {
            month,
            at,
            spend: spend.clone(),
        });
        Ok(spend)
    }

    /// The month's records, each priced with today's rates.
    fn month_records(&self, month: Month) -> Result<Vec<CostRecord>, RepositoryError> {
        let rates = self.rates()?;
        Ok(self
            .costs
            .costs_between(self.owner, month.start(), month.end())?
            .into_iter()
            .map(|record| record.priced_with(&rates))
            .collect())
    }

    /// What `call` is estimated at: its ceiling when it has one, else
    /// what such calls usually use.
    fn planned(&self, call: &PlannedCall, rates: &RateTable) -> Result<Metered, RepositoryError> {
        match call.ceiling {
            Some(most) => Ok(most.times(call.calls)),
            None => self.typical_at(call, rates),
        }
    }

    /// What `calls` would spend together, and whether some call has no
    /// rate (so the amount is short).
    pub(crate) fn price(&self, calls: &[PlannedCall]) -> Result<(Money, bool), RepositoryError> {
        self.price_at(&self.rates()?, calls)
    }

    /// `price` at `rates`, read once for a list of prices.
    pub(crate) fn price_at(
        &self,
        rates: &RateTable,
        calls: &[PlannedCall],
    ) -> Result<(Money, bool), RepositoryError> {
        let mut total = Money::ZERO;
        let mut partial = false;
        for call in &self.paid_calls(calls) {
            match rates.price(call.provider, &call.model, &self.planned(call, rates)?) {
                Some(amount) => total = total.saturating_add(amount),
                None => partial = true,
            }
        }
        Ok((total, partial))
    }

    /// Every budget a call can count against.
    pub(crate) fn budgets(&self) -> Result<Budgets, RepositoryError> {
        Ok(Budgets {
            app: self.costs.budgets(self.owner)?,
            projects: self.costs.project_budgets(self.owner)?,
        })
    }

    /// What `calls` would spend, per provider, against this month's
    /// budgets: for each provider, the budget of the key `payer` says
    /// would pay, against what that key paid this month.
    pub(crate) fn estimate(
        &self,
        calls: &[PlannedCall],
        payer: &dyn Fn(Provider) -> KeyPayer,
    ) -> Result<SpendEstimate, RepositoryError> {
        self.estimate_of(&self.paid_calls(calls), payer)
    }

    /// `estimate` of calls already settled on their provider
    /// ([`CostBook::settled`]).
    pub(crate) fn estimate_of(
        &self,
        paid: &[PlannedCall],
        payer: &dyn Fn(Provider) -> KeyPayer,
    ) -> Result<SpendEstimate, RepositoryError> {
        let rates = self.rates()?;
        let spend = self.month_spend(Month::of(bardo_domain::now()))?;
        let budgets = self.budgets()?;
        let mut providers: Vec<ProviderEstimate> = Vec::new();
        let mut unpriced: Vec<(Provider, String)> = Vec::new();
        for call in paid {
            let amount = rates.price(call.provider, &call.model, &self.planned(call, &rates)?);
            let model = (call.provider, call.model.to_string());
            if amount.is_none() && !unpriced.contains(&model) {
                unpriced.push(model);
            }
            match providers.iter_mut().find(|p| p.provider == call.provider) {
                Some(estimate) => {
                    estimate.at_most |= call.at_most;
                    estimate.amount = estimate
                        .amount
                        .zip(amount)
                        .map(|(a, b)| a.saturating_add(b));
                }
                None => {
                    let paid_by = payer(call.provider);
                    providers.push(ProviderEstimate {
                        provider: call.provider,
                        amount,
                        spent: spend.paid_by(paid_by, call.provider),
                        budget: None,
                        level: None,
                        paid_by,
                        at_most: call.at_most,
                    });
                }
            }
        }
        for estimate in &mut providers {
            if let Some(monthly) = budgets.of(estimate.paid_by, estimate.provider) {
                let budget = Budget {
                    provider: estimate.provider,
                    monthly,
                };
                estimate.budget = Some(monthly);
                estimate.level =
                    Some(budget.level(estimate.spent, estimate.amount.unwrap_or_default()));
            }
        }
        Ok(SpendEstimate {
            providers,
            cap: None,
            unpriced,
        })
    }
}

impl CostBook {
    /// Whether the Claude API key may pay `request`, which the Claude
    /// plan refused (#549, ADR-0060 §4): the estimate and budget check any
    /// paid text call passes before it is sent, made now because the job
    /// was started as the plan's, at no charge. `Err` says why not (in
    /// English, for the job's failure): the call would reach Claude's
    /// budget this month or pass its video's cap, has no price, or could
    /// not be priced at all.
    ///
    /// The call is the one this thread noted with [`CostBook::paying`];
    /// one sent without a note is priced at the most its request allows.
    /// The video's cap is the one of the video's own format; a video that
    /// takes its format from the channel is held to the default format's,
    /// which is the lower one.
    pub(crate) fn key_may_pay(
        &self,
        provider: Provider,
        model: Option<&'static str>,
        request: &TextRequest,
    ) -> Result<(), String> {
        let (mut call, project) = SENDING
            .with(|sending| {
                sending
                    .borrow()
                    .as_ref()
                    .filter(|sending| {
                        matches!(
                            sending.call.provider,
                            Provider::Claude
                                | Provider::ClaudePlan
                                | Provider::OpenAi
                                | Provider::ChatGptPlan
                                | Provider::Gemini
                                | Provider::GooglePlan
                        ) && !sending.call.on_the_web
                    })
                    .map(|sending| (sending.call.clone(), sending.project))
            })
            .unwrap_or_else(|| {
                let most = Metered {
                    output_tokens: u64::from(if provider == Provider::OpenAi {
                        bardo_ai::openai::max_output_tokens(request.effort, request.answer_tokens)
                    } else if provider == Provider::Gemini {
                        bardo_ai::gemini_text::max_output_tokens(
                            request.effort,
                            request.answer_tokens,
                        )
                    } else {
                        bardo_ai::claude::max_tokens(request.effort, request.answer_tokens)
                    }),
                    ..Metered::default()
                };
                let call = PlannedCall::text(CostPurpose::Script, request)
                    .with_model(bardo_ai::claude::model_id(request.model));
                let input = call.known(Metered::default()).input_tokens;
                (
                    call.with_ceiling(Metered {
                        input_tokens: input,
                        ..most
                    }),
                    None,
                )
            });
        call.provider = provider;
        if let Some(model) = model {
            call.model = Cow::Borrowed(model);
        }
        self.may_pay(call, project)
    }

    /// Whether the key of `call`'s provider may pay it for `project`, by
    /// the same check: `Err` says why not.
    pub(crate) fn may_pay(
        &self,
        call: PlannedCall,
        project: Option<VideoProjectId>,
    ) -> Result<(), String> {
        self.may_pay_together(&[call], project)
    }

    /// [`Self::may_pay`] for calls, already settled on their providers,
    /// that go one after the other for the same thing.
    pub(crate) fn may_pay_together(
        &self,
        calls: &[PlannedCall],
        project: Option<VideoProjectId>,
    ) -> Result<(), String> {
        let payer = |provider| crate::project_keys::payer_used(provider).unwrap_or(KeyPayer::App);
        let unknown = |error: RepositoryError| format!("its price could not be checked ({error})");
        let estimate = self.estimate_of(calls, &payer).map_err(unknown)?;
        if estimate.is_partial() {
            return Err("it has no price in the rate table".to_owned());
        }
        if let Some(reached) = estimate.over_budget().next() {
            return Err(format!(
                "it would reach {}'s budget this month",
                match reached.provider {
                    Provider::OpenAi => "OpenAI",
                    Provider::Gemini => "Gemini",
                    _ => "Claude",
                }
            ));
        }
        if let Some(project) = project
            && let Some(video) = self.themes.project(project).map_err(unknown)?
            && let Some(cap) = video
                .spend_cap
                .amount(video.format(bardo_domain::VideoFormat::default()))
        {
            let rates = self.rates().map_err(unknown)?;
            let spent: Money = self
                .costs
                .project_costs(project)
                .map_err(unknown)?
                .into_iter()
                .map(|record| record.priced_with(&rates).cost.amount())
                .sum();
            if estimate.passes(spent, cap) {
                return Err("it would pass the video's spending cap".to_owned());
            }
        }
        Ok(())
    }
}

/// Why a cost action did not happen.
#[derive(Debug, thiserror::Error)]
pub enum CostError {
    /// The typed budget is not an amount.
    #[error("invalid budget: {0}")]
    InvalidBudget(MoneyError),
    #[error("invalid rate: {0}")]
    InvalidRate(RateFieldError),
    /// The provider is free (a quota), so it has no budget.
    #[error("{0} is not a paid provider")]
    NotPaid(Provider),
    /// A project's budget counts what its own key pays: without one, it
    /// has nothing to count.
    #[error("the project has no {0} key of its own")]
    NoProjectKey(Provider),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl CostError {
    /// What the costs screen says.
    pub fn message(&self) -> Text {
        match self {
            CostError::InvalidBudget(error) => Text::MoneyError(*error),
            CostError::InvalidRate(error) => Text::RateFieldError(*error),
            CostError::NotPaid(_) => Text::CostsNotPaid,
            CostError::NoProjectKey(_) => Text::ProjectBudgetNeedsKey,
            CostError::Repository(_) => Text::CostsNotSaved,
        }
    }
}

/// A paid provider's spend in a month, against the app's budget for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderSpend {
    pub provider: Provider,
    /// Everything spent with the provider, whichever key paid.
    pub spent: Money,
    /// Of `spent`, what projects' own keys paid: it counts against their
    /// budgets, not the app's (#343).
    pub project_keys: Money,
    /// The app's budget, for what the app's key paid.
    pub budget: Option<Money>,
    /// `None` without a budget.
    pub level: Option<BudgetLevel>,
    /// Of the budget, in whole percent; `None` without a budget.
    pub percent: Option<u64>,
}

impl ProviderSpend {
    /// What the app's key paid: what `budget`, `level` and `percent`
    /// measure.
    pub fn by_app(&self) -> Money {
        self.spent.saturating_sub(self.project_keys)
    }
}

/// What a project's own key paid a provider in a month, against the
/// project's budget for it (#343).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectKeySpend {
    pub project: ProjectId,
    /// `None` once the project is gone.
    pub name: Option<String>,
    pub color: Option<ProjectColor>,
    pub provider: Provider,
    /// Whether the project still keeps its own key for the provider.
    pub saved: bool,
    pub spent: Money,
    pub budget: Option<Money>,
    /// `None` without a budget.
    pub level: Option<BudgetLevel>,
    /// Of the budget, in whole percent; `None` without a budget.
    pub percent: Option<u64>,
}

/// Spend on one channel or video. `name` is `None` when what it was for
/// is gone and left no name, or when there is none to name (`for_none`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpendRow {
    pub name: Option<String>,
    /// For a channel's row: what was spent on things of no channel, such as
    /// a learned style or a narrator.
    pub for_none: bool,
    /// For a video, its channel's name.
    pub channel: Option<String>,
    pub amount: Money,
    /// For a video the user deleted: its kept name and when (#336).
    pub deleted: Option<crate::DeletedName>,
}

/// Spend on one project. `name` is the project's name now, or the name
/// it had on its latest record when it is gone; `None` for records that
/// were for no project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectSpendRow {
    pub project: Option<ProjectId>,
    pub name: Option<String>,
    /// `None` when the project is gone or there is none.
    pub color: Option<ProjectColor>,
    pub amount: Money,
    /// For a project the user deleted: its kept name and when (#336).
    pub deleted: Option<crate::DeletedName>,
}

/// One line of the rate table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateRow {
    pub rate: Rate,
    /// The built-in price for the same provider, model and meter.
    pub default: Option<Money>,
    /// Whether the user changed or added it.
    pub changed: bool,
}

/// The costs screen for one month.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostsView {
    pub month: Month,
    pub total: Money,
    /// Every paid provider, in settings order.
    pub providers: Vec<ProviderSpend>,
    /// Every project that spent this month, most spent first, whatever
    /// the filter; deleted ones are in `deleted_projects`.
    pub projects: Vec<ProjectSpendRow>,
    /// The deleted projects that spent this month, most spent first: one
    /// line *Deleted projects* that opens (#336).
    pub deleted_projects: Vec<ProjectSpendRow>,
    /// The filter `channels` and `videos` were read with.
    pub filter: ProjectFilter,
    /// Most spent first.
    pub channels: Vec<SpendRow>,
    /// Most spent first.
    pub videos: Vec<SpendRow>,
    /// Models that ran this month without a rate: their calls count as
    /// nothing until one is added.
    pub unpriced: Vec<(Provider, String)>,
    pub rates: Vec<RateRow>,
    /// The projects' own keys and their budgets (#343), every project's
    /// whatever the filter: with `providers` they add up to `total`, and
    /// the summary counts their budgets (#873).
    pub project_keys: Vec<ProjectKeySpend>,
    /// The month's runs on the user's Claude plan (#548), under the
    /// filter; `None` without any.
    pub plan: Option<PlanSpend>,
    /// The month's requests on the user's ChatGPT plan (#572), valued at
    /// OpenAI's API rates; `None` without any.
    pub chatgpt_plan: Option<PlanSpend>,
    /// The month's runs on the user's Google AI plan (#578), valued at the
    /// Gemini API's rates; `None` without any.
    pub google_plan: Option<PlanSpend>,
}

/// What the Claude plan wrote in a month: no money, and what the same
/// tokens would have cost on the Claude API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanSpend {
    pub runs: u64,
    /// At Claude's rates today; models without a rate count as nothing.
    pub api_value: Money,
}

/// The plan runs among `records`, with their value at Claude's `rates`.
fn plan_spend<'a>(
    records: impl IntoIterator<Item = &'a CostRecord>,
    rates: &RateTable,
) -> Option<PlanSpend> {
    plan_spend_of(Provider::ClaudePlan, Provider::Claude, records, rates)
}

/// The runs on `plan` among `records`, with their value at the rates of
/// `api`, the provider whose API the plan stands in for.
fn plan_spend_of<'a>(
    plan: Provider,
    api: Provider,
    records: impl IntoIterator<Item = &'a CostRecord>,
    rates: &RateTable,
) -> Option<PlanSpend> {
    let mut spend = PlanSpend {
        runs: 0,
        api_value: Money::ZERO,
    };
    for record in records.into_iter().filter(|record| record.provider == plan) {
        spend.runs += 1;
        if let Some(value) = rates.price(api, &record.model, &record.usage) {
            spend.api_value = spend.api_value.saturating_add(value);
        }
    }
    (spend.runs > 0).then_some(spend)
}

/// A month at a glance: the spend, how the budgets stand together, and
/// the budgets that call for attention.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpendSummary {
    pub total: Money,
    /// Paid providers that spent something.
    pub providers_used: usize,
    /// Budgets set: the app's and those of projects' own keys (#873).
    pub budgets: usize,
    /// What was spent against the budgets, of the budgets together, in
    /// whole percent; `None` without budgets.
    pub budget_percent: Option<u64>,
    /// The budgets from 80% on, the ones reached first, the app's before
    /// the projects'.
    pub alerts: Vec<BudgetStanding>,
}

impl SpendSummary {
    /// The worst level among the budgets.
    pub fn level(&self) -> BudgetLevel {
        self.alerts
            .iter()
            .map(|alert| alert.level)
            .max()
            .unwrap_or(BudgetLevel::Under)
    }
}

impl CostsView {
    /// Every budget of the month and where it stands: the app's in settings
    /// order, then those of projects' own keys.
    fn budgets(&self) -> Vec<BudgetStanding> {
        let app = self.providers.iter().filter_map(|spend| {
            Some(BudgetStanding {
                provider: spend.provider,
                paid_by: KeyPayer::App,
                spent: spend.by_app(),
                budget: spend.budget?,
                level: spend.level?,
                percent: spend.percent?,
            })
        });
        let projects = self.project_keys.iter().filter_map(|key| {
            Some(BudgetStanding {
                provider: key.provider,
                paid_by: KeyPayer::Project(key.project),
                spent: key.spent,
                budget: key.budget?,
                level: key.level?,
                percent: key.percent?,
            })
        });
        app.chain(projects).collect()
    }

    /// Whether the month has nothing to say of a provider: no spending by
    /// any key, no budget, and no call that ran without a price.
    pub fn is_unused(&self, spend: &ProviderSpend) -> bool {
        spend.spent.is_zero()
            && spend.budget.is_none()
            && !self
                .unpriced
                .iter()
                .any(|(provider, _)| *provider == spend.provider)
    }

    pub fn summary(&self) -> SpendSummary {
        let budgets = self.budgets();
        let together = Budget {
            // Which provider does not matter for the percentage.
            provider: Provider::Claude,
            monthly: budgets.iter().map(|budget| budget.budget).sum(),
        };
        let spent: Money = budgets.iter().map(|budget| budget.spent).sum();
        let mut alerts: Vec<BudgetStanding> = budgets
            .iter()
            .filter(|budget| budget.level != BudgetLevel::Under)
            .copied()
            .collect();
        // Stable, so budgets keep their order within a level.
        alerts.sort_by_key(|alert| std::cmp::Reverse(alert.level));
        SpendSummary {
            total: self.total,
            providers_used: self
                .providers
                .iter()
                .filter(|spend| !spend.spent.is_zero())
                .count(),
            budgets: budgets.len(),
            budget_percent: (!budgets.is_empty()).then(|| together.percent_used(spent)),
            alerts,
        }
    }
}

impl Bardo {
    /// The month now, in UTC as providers bill.
    pub fn current_month(&self) -> Month {
        Month::of(bardo_domain::now())
    }

    /// What `calls` would spend for the open project, where work screens
    /// queue: against its own keys' budgets where it has its own keys,
    /// else the app's.
    pub(crate) fn estimate(&self, calls: &[PlannedCall]) -> Result<SpendEstimate, RepositoryError> {
        self.estimate_for(self.open_project_id()?, calls)
    }

    /// What `calls` would spend for work of `project` (`None` for work of
    /// no project, paid with the app's keys).
    pub(crate) fn estimate_for(
        &self,
        project: Option<ProjectId>,
        calls: &[PlannedCall],
    ) -> Result<SpendEstimate, RepositoryError> {
        self.cost_book
            .estimate(calls, &|provider| self.payer_for(project, provider))
    }

    /// [`Self::estimate_for`] of calls already settled on who is paid.
    pub(crate) fn estimate_settled(
        &self,
        project: Option<ProjectId>,
        calls: &[PlannedCall],
    ) -> Result<SpendEstimate, RepositoryError> {
        self.cost_book
            .estimate_of(calls, &|provider| self.payer_for(project, provider))
    }

    /// Estimates `calls` for the open project and, past a budget, returns
    /// the estimate unless the user confirmed.
    pub(crate) fn check_budget(
        &self,
        calls: &[PlannedCall],
        consent: BudgetConsent,
    ) -> Result<Result<(), SpendEstimate>, RepositoryError> {
        self.check_budget_for(self.open_project_id()?, calls, consent)
    }

    /// `check_budget` for work of `project`.
    pub(crate) fn check_budget_for(
        &self,
        project: Option<ProjectId>,
        calls: &[PlannedCall],
        consent: BudgetConsent,
    ) -> Result<Result<(), SpendEstimate>, RepositoryError> {
        if consent == BudgetConsent::Confirmed {
            return Ok(Ok(()));
        }
        let estimate = self.estimate_for(project, calls)?;
        Ok(if estimate.asks() {
            Err(estimate)
        } else {
            Ok(())
        })
    }

    /// The budgets past 80% or reached this month, the reached ones first:
    /// what a screen with paid actions says once (#462).
    pub fn budget_alerts(&self) -> Result<Vec<BudgetStanding>, RepositoryError> {
        let mut alerts = self.budgets_at_work()?;
        alerts.retain(|budget| budget.level != BudgetLevel::Under);
        alerts.sort_by_key(|alert| std::cmp::Reverse(alert.level));
        Ok(alerts)
    }

    /// The budget closest to its limit among those of [`Self::budget_alerts`]
    /// and the ones still under 80% (#873); between two as far along, the one
    /// with less money left. `None` without a budget.
    pub(crate) fn closest_budget(&self) -> Result<Option<BudgetStanding>, RepositoryError> {
        // Of two alike `max_by_key` keeps the last: reversed, the first.
        Ok(self.budgets_at_work()?.into_iter().rev().max_by_key(|b| {
            let left = b.budget.saturating_sub(b.spent);
            (b.level, b.percent, std::cmp::Reverse(left))
        }))
    }

    /// The budgets work on screen can count against, and where they stand
    /// this month: the open project's own keys' where it has its own keys,
    /// and the app's, which pays the rest and whatever belongs to no
    /// project (a global narrator's look drawn while a project is open).
    fn budgets_at_work(&self) -> Result<Vec<BudgetStanding>, RepositoryError> {
        let project = self.open_project_id()?;
        let book = &self.cost_book;
        let budgets = book.budgets()?;
        if budgets.app.is_empty() && budgets.projects.is_empty() {
            return Ok(Vec::new());
        }
        let spend = book.month_spend(self.current_month())?;
        Ok(Provider::paid()
            .flat_map(|provider| {
                let own =
                    Some(self.payer_for(project, provider)).filter(|own| *own != KeyPayer::App);
                own.into_iter()
                    .chain([KeyPayer::App])
                    .map(move |paid_by| (provider, paid_by))
            })
            .filter_map(|(provider, paid_by)| {
                let monthly = budgets.of(paid_by, provider)?;
                let budget = Budget { provider, monthly };
                let spent = spend.paid_by(paid_by, provider);
                Some(BudgetStanding {
                    provider,
                    paid_by,
                    spent,
                    budget: monthly,
                    level: budget.level(spent, Money::ZERO),
                    percent: budget.percent_used(spent),
                })
            })
            .collect())
    }

    /// What a video project cost so far.
    pub(crate) fn project_spend(&self, project: VideoProjectId) -> Result<Money, RepositoryError> {
        let rates = self.cost_book.rates()?;
        Ok(self
            .cost_book
            .costs
            .project_costs(project)?
            .into_iter()
            .map(|record| record.priced_with(&rates).cost.amount())
            .sum())
    }

    /// The costs screen for `month`, every project.
    pub fn costs(&self, month: Month) -> Result<CostsView, CostError> {
        self.costs_for(month, ProjectFilter::All)
    }

    /// The filter Costs and Jobs start on: the open project.
    pub fn starting_filter(&self) -> ProjectFilter {
        match self.open_project_id() {
            Ok(Some(project)) => ProjectFilter::Project(project),
            _ => ProjectFilter::All,
        }
    }

    /// The costs screen for `month`: the totals, budgets and projects stay
    /// the profile's; channels and videos are those `filter` keeps.
    pub fn costs_for(&self, month: Month, filter: ProjectFilter) -> Result<CostsView, CostError> {
        let book = &self.cost_book;
        let records = book.month_records(month)?;
        let spend = Spend::of(&records);
        let kept = Spend::of(
            records
                .iter()
                .filter(|record| filter.keeps(record.origin.project)),
        );
        let known = self.projects().unwrap_or_default();
        let deletions = self.deleted_work();
        let deletion = |id: uuid::Uuid| {
            deletions
                .iter()
                .find(|deleted| deleted.id == id)
                .map(crate::DeletedName::from)
        };
        let (deleted_projects, projects): (Vec<ProjectSpendRow>, Vec<ProjectSpendRow>) = spend
            .owners
            .iter()
            .map(|(id, name, amount)| {
                let now = id.and_then(|id| known.iter().find(|project| project.id == id));
                let deleted = match (id, now) {
                    (Some(id), None) => deletion(id.as_uuid()),
                    _ => None,
                };
                ProjectSpendRow {
                    project: *id,
                    name: match &deleted {
                        Some(deleted) => deleted.name.clone(),
                        None => now
                            .map(|project| project.name().to_owned())
                            .or_else(|| name.clone()),
                    },
                    color: now.map(|project| project.details.color()),
                    amount: *amount,
                    deleted,
                }
            })
            .partition(|row| row.deleted.is_some());
        // The names records kept, the latest of each, for what is gone.
        let mut kept_titles: std::collections::HashMap<VideoProjectId, String> =
            std::collections::HashMap::new();
        let mut kept_channels: std::collections::HashMap<String, String> =
            std::collections::HashMap::new();
        for record in &records {
            if let (Some(video), Some(title)) = (record.project, &record.origin.video_title) {
                kept_titles.insert(video, title.clone());
            }
            if let (Some(channel), Some(name)) = (record.channel, &record.origin.channel_name) {
                kept_channels.insert(channel.to_string(), name.clone());
            }
        }
        let budgets = book.budgets()?;
        let providers = Provider::paid()
            .map(|provider| {
                let spent = spend.provider(provider);
                // The app's budget counts what the app's key paid.
                let by_app = spend.paid_by(KeyPayer::App, provider);
                let budget = budgets
                    .of(KeyPayer::App, provider)
                    .map(|monthly| Budget { provider, monthly });
                ProviderSpend {
                    provider,
                    spent,
                    project_keys: spent.saturating_sub(by_app),
                    budget: budget.map(|b| b.monthly),
                    level: budget.map(|b| b.level(by_app, Money::ZERO)),
                    percent: budget.map(|b| b.percent_used(by_app)),
                }
            })
            .collect();
        let project_keys = self.project_key_spend(&spend, &budgets, &known);

        let mut channels = Vec::new();
        for (channel, amount) in &kept.channels {
            let name = match channel {
                Some(id) => self
                    .channels
                    .get(*id)?
                    .map(|channel| channel.details.name().to_owned())
                    .or_else(|| kept_channels.get(&id.to_string()).cloned()),
                None => None,
            };
            channels.push(SpendRow {
                name,
                for_none: channel.is_none(),
                channel: None,
                amount: *amount,
                deleted: None,
            });
        }
        let mut videos = Vec::new();
        for (video, amount) in &kept.projects {
            let project = self.themes.project(*video)?;
            let row = match project {
                Some(project) => SpendRow {
                    channel: match project.channel {
                        Some(channel) => self
                            .channels
                            .get(channel)?
                            .map(|channel| channel.details.name().to_owned()),
                        None => None,
                    },
                    name: Some(project.title),
                    for_none: false,
                    amount: *amount,
                    deleted: None,
                },
                None => {
                    let deleted = deletion(video.as_uuid());
                    let forgotten = deleted.as_ref().is_some_and(|d| d.name.is_none());
                    let record = records
                        .iter()
                        .rfind(|record| record.project == Some(*video));
                    SpendRow {
                        name: if forgotten {
                            None
                        } else {
                            kept_titles.get(video).cloned()
                        },
                        for_none: false,
                        channel: record.and_then(|record| record.origin.channel_name.clone()),
                        amount: *amount,
                        deleted,
                    }
                }
            };
            videos.push(row);
        }

        let plan = plan_spend(
            records
                .iter()
                .filter(|record| filter.keeps(record.origin.project)),
            &book.rates()?,
        );
        // Nothing of the ChatGPT plan shows while its route is off (#572).
        let chatgpt_plan = if self.claude_route.chatgpt_offered() {
            plan_spend_of(
                Provider::ChatGptPlan,
                Provider::OpenAi,
                records
                    .iter()
                    .filter(|record| filter.keeps(record.origin.project)),
                &book.rates()?,
            )
        } else {
            None
        };
        let google_plan = plan_spend_of(
            Provider::GooglePlan,
            Provider::Gemini,
            records
                .iter()
                .filter(|record| filter.keeps(record.origin.project)),
            &book.rates()?,
        );
        let changes = book.costs.rate_changes(self.profile.id)?;
        let defaults = default_rates();
        let rates = RateTable::with_changes(defaults, &changes)
            .rates()
            .iter()
            .map(|rate| {
                let same = |other: &&Rate| {
                    other.provider == rate.provider
                        && other.model == rate.model
                        && other.meter == rate.meter
                };
                RateRow {
                    default: defaults.iter().find(same).map(|default| default.price),
                    changed: changes.iter().any(|change| same(&change)),
                    rate: rate.clone(),
                }
            })
            .collect();

        Ok(CostsView {
            month,
            total: spend.total,
            providers,
            projects,
            deleted_projects,
            filter,
            channels,
            videos,
            unpriced: spend.unpriced,
            rates,
            project_keys,
            plan,
            chatgpt_plan,
            google_plan,
        })
    }

    /// The projects' own keys that have a budget, are saved, or paid
    /// something this month, by project name then provider.
    fn project_key_spend(
        &self,
        spend: &Spend,
        budgets: &Budgets,
        known: &[bardo_domain::Project],
    ) -> Vec<ProjectKeySpend> {
        let mut keys: Vec<(ProjectId, Provider)> = self
            .provider_keys
            .project_states()
            .map(|(project, provider, _)| (project, provider))
            .chain(
                spend
                    .project_keys
                    .iter()
                    .map(|(project, provider, _)| (*project, *provider)),
            )
            .chain(
                budgets
                    .projects
                    .iter()
                    .map(|set| (set.project, set.budget.provider)),
            )
            .filter(|(_, provider)| provider.is_paid())
            .collect();
        keys.sort();
        keys.dedup();
        // A deleted project keeps the name its costs keep (#336).
        let deletions = self.deleted_work();
        let kept_name = |project: ProjectId| {
            deletions
                .iter()
                .find(|deleted| deleted.id == project.as_uuid())
                .and_then(|deleted| crate::DeletedName::from(deleted).name)
                .or_else(|| {
                    spend
                        .owners
                        .iter()
                        .find(|(id, _, _)| *id == Some(project))
                        .and_then(|(_, name, _)| name.clone())
                })
        };
        let mut rows: Vec<ProjectKeySpend> = keys
            .into_iter()
            .map(|(project, provider)| {
                let now = known.iter().find(|known| known.id == project);
                let spent = spend.paid_by(KeyPayer::Project(project), provider);
                let budget = budgets
                    .of(KeyPayer::Project(project), provider)
                    .map(|monthly| Budget { provider, monthly });
                ProjectKeySpend {
                    project,
                    name: now
                        .map(|project| project.name().to_owned())
                        .or_else(|| kept_name(project)),
                    color: now.map(|project| project.details.color()),
                    provider,
                    saved: self.project_has_key(project, provider),
                    spent,
                    budget: budget.map(|b| b.monthly),
                    level: budget.map(|b| b.level(spent, Money::ZERO)),
                    percent: budget.map(|b| b.percent_used(spent)),
                }
            })
            .collect();
        rows.sort_by(|a, b| {
            a.name
                .as_deref()
                .map(str::to_lowercase)
                .cmp(&b.name.as_deref().map(str::to_lowercase))
                .then(a.project.cmp(&b.project))
                .then(a.provider.cmp(&b.provider))
        });
        rows
    }

    /// Sets `provider`'s monthly budget from the typed amount.
    pub fn set_budget(&self, provider: Provider, amount: &str) -> Result<Budget, CostError> {
        if !provider.is_paid() {
            return Err(CostError::NotPaid(provider));
        }
        let budget = Budget {
            provider,
            monthly: Money::parse(amount).map_err(CostError::InvalidBudget)?,
        };
        self.cost_book.costs.save_budget(self.profile.id, &budget)?;
        Ok(budget)
    }

    /// Removes `provider`'s budget: its jobs no longer warn or ask.
    pub fn remove_budget(&self, provider: Provider) -> Result<(), CostError> {
        Ok(self
            .cost_book
            .costs
            .remove_budget(self.profile.id, provider)?)
    }

    /// Sets the price of `meter` for `provider`'s models starting with
    /// `model`, replacing the built-in one if there is one. New calls are
    /// priced with it; recorded ones keep their cost.
    pub fn save_rate(
        &self,
        provider: Provider,
        model: &str,
        meter: Meter,
        price: &str,
    ) -> Result<Rate, CostError> {
        let rate = Rate::new(provider, model, meter, price).map_err(CostError::InvalidRate)?;
        self.cost_book.costs.save_rate(self.profile.id, &rate)?;
        Ok(rate)
    }

    /// Drops the user's price: a built-in rate comes back, an added one
    /// goes.
    pub fn reset_rate(
        &self,
        provider: Provider,
        model: &str,
        meter: Meter,
    ) -> Result<(), CostError> {
        Ok(self
            .cost_book
            .costs
            .remove_rate(self.profile.id, provider, model, meter)?)
    }
}

/// Who was asked for a call cut short, as its failure's detail is led.
pub(crate) fn cut_short_name(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "Claude",
        Provider::ClaudePlan => "Claude plan",
        Provider::ChatGptPlan => "ChatGPT plan",
        Provider::GooglePlan => "Google AI plan",
        Provider::OpenAi => "OpenAI",
        Provider::ElevenLabs => "ElevenLabs",
        Provider::Gemini => "Gemini",
        Provider::TypeSafe => "JEV",
        other => other.code(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::time::SystemTime;

    fn price(provider: Provider, model: &str, meter: Meter) -> Option<Money> {
        RateTable::new(default_rates().to_vec())
            .rate(provider, model, meter)
            .map(|rate| rate.price)
    }

    #[test]
    fn plan_runs_cost_nothing_and_show_what_the_api_would_have_charged() {
        use bardo_domain::{CostRecordId, KeyPayer, ProfileId, WorkOrigin};

        let rates = RateTable::new(default_rates().to_vec());
        let run = |provider, model: &str| CostRecord {
            id: CostRecordId::new(),
            owner: ProfileId::new(),
            provider,
            model: model.into(),
            purpose: CostPurpose::Script,
            usage: Metered {
                input_tokens: 1_000_000,
                output_tokens: 100_000,
                ..Metered::default()
            },
            cost: Cost::Estimated(Money::ZERO),
            channel: None,
            project: None,
            job: None,
            at: SystemTime::UNIX_EPOCH,
            origin: WorkOrigin::default(),
            paid_by: KeyPayer::App,
        };
        let opus = bardo_ai::claude::MODEL;
        assert_eq!(
            rates.price(
                Provider::ClaudePlan,
                opus,
                &run(Provider::ClaudePlan, opus).usage
            ),
            Some(Money::ZERO),
            "the plan is never charged"
        );
        let records = [
            run(Provider::ClaudePlan, opus),
            run(Provider::ClaudePlan, "a-model-without-a-rate"),
            run(Provider::Claude, opus),
        ];
        let spend = plan_spend(&records, &rates).unwrap();
        assert_eq!(spend.runs, 2);
        // US$ 4 for a million in, US$ 2 for a hundred thousand out.
        assert_eq!(spend.api_value, Money::parse("6").unwrap());
        assert_eq!(plan_spend(&records[2..], &rates), None);
    }

    #[test]
    fn the_built_in_rates_price_every_model_bardo_calls() {
        let dollars = |text| Some(Money::parse(text).unwrap());
        let claude = bardo_ai::claude::MODEL;
        assert_eq!(
            price(Provider::Claude, claude, Meter::InputTokens),
            dollars("4")
        );
        assert_eq!(
            price(Provider::Claude, claude, Meter::OutputTokens),
            dollars("20")
        );
        let speech = bardo_domain::NarrationModel::MultilingualV2.code();
        assert_eq!(
            price(Provider::ElevenLabs, speech, Meter::Characters),
            dollars("0.08")
        );
        let image = bardo_ai::gemini::IMAGE_MODEL;
        for (meter, expected) in [
            (Meter::InputTokens, "1.50"),
            (Meter::OutputTokens, "7.50"),
            (Meter::ImageTokens, "30"),
        ] {
            assert_eq!(price(Provider::Gemini, image, meter), dollars(expected));
        }
        // JEV answers with its version, e.g. `jev-1.16.0`.
        for model in [bardo_ai::jev::MODEL, "jev-1.13.0"] {
            assert_eq!(
                price(Provider::TypeSafe, model, Meter::InputTokens),
                dollars("0.042")
            );
        }
    }

    #[test]
    fn the_built_in_rates_price_every_gemini_text_model() {
        // #566: the cache's reads at their own rate, thinking as output.
        let dollars = |text| Some(Money::parse(text).unwrap());
        let models = bardo_ai::gemini_text::MAIN_MODELS
            .into_iter()
            .chain([bardo_ai::gemini_text::QUICK_MODEL]);
        let expected = [
            ("3.00", "0.15", "15.00"),
            ("4.00", "0.20", "20.00"),
            ("1.50", "0.075", "7.50"),
            ("0.30", "0.03", "2.50"),
        ];
        for (model, (input, cached, output)) in models.zip(expected) {
            for (meter, price_of) in [
                (Meter::InputTokens, input),
                (Meter::CacheReadTokens, cached),
                (Meter::OutputTokens, output),
            ] {
                assert_eq!(
                    price(Provider::Gemini, model, meter),
                    dollars(price_of),
                    "{model} {meter:?}"
                );
            }
        }
    }

    #[test]
    fn the_built_in_rates_price_every_clip_model_no_provider_quotes() {
        let second = |provider, model: &str| price(provider, model, Meter::VideoSeconds);
        // ModelArk and Kling quote nothing and a plan clip is priced in dollars by
        // the table alone: a model with no rate would be paid for unseen.
        for (provider, models) in [
            (Provider::BytePlus, bardo_ai::byteplus_clips::models()),
            (Provider::Kling, bardo_ai::kling::models()),
            (
                Provider::HiggsfieldPlan,
                bardo_ai::higgsfield_plan::models(),
            ),
        ] {
            for model in models {
                let id = model.id.model();
                assert!(second(provider, id).is_some(), "{provider:?} {id}");
            }
        }
        // Seedance's 2.6 series (#730) and Kling's 4.0 (#731).
        for (provider, model, expected) in [
            (Provider::Kling, "kling-4.0/720p", "0.157"),
            (Provider::Kling, "kling-4.0/1080p", "0.235"),
            (Provider::Kling, "kling-4.0-flash/720p", "0.094"),
            (Provider::Higgsfield, "kling-video/v4.0/720p", "0.1257"),
            (Provider::Higgsfield, "kling-video/v4.0/1080p", "0.1879"),
            (Provider::Higgsfield, "kling-video/v4.0-flash/720p", "0.094"),
            (Provider::HiggsfieldPlan, "kling4_0/720p", "0.1225"),
            (Provider::HiggsfieldPlan, "kling4_0/1080p", "0.18375"),
            (Provider::HiggsfieldPlan, "kling_4_0_flash/720p", "0.0735"),
            (Provider::BytePlus, "seedance-2-6-flash/720p", "0.1015"),
            (Provider::BytePlus, "seedance-2-6-flash/1080p", "0.2041"),
            (Provider::BytePlus, "seedance-2-6/720p", "0.2527"),
            (Provider::BytePlus, "seedance-2-6/1080p", "0.6221"),
            (Provider::HiggsfieldPlan, "seedance_2_6/720p", "0.392"),
            (Provider::HiggsfieldPlan, "seedance_2_6/1080p", "0.882"),
            (Provider::HiggsfieldPlan, "seedance_2_6_flash/720p", "0.147"),
            (
                Provider::HiggsfieldPlan,
                "seedance_2_6_flash/1080p",
                "0.294",
            ),
        ] {
            assert_eq!(
                second(provider, model),
                Some(Money::parse(expected).unwrap()),
                "{model}"
            );
        }
    }

    #[test]
    fn the_built_in_rates_price_every_gemini_picture_model() {
        // #568: input, thinking as output, and the picture apart.
        let dollars = |text| Some(Money::parse(text).unwrap());
        let models = bardo_ai::gemini::image_models();
        let expected = [("1.50", "7.50", "30"), ("2.00", "12.00", "120")];
        assert_eq!(models.len(), expected.len());
        for (model, (input, output, image)) in models.iter().zip(expected) {
            let model = model.id.model();
            for (meter, price_of) in [
                (Meter::InputTokens, input),
                (Meter::OutputTokens, output),
                (Meter::ImageTokens, image),
            ] {
                assert_eq!(
                    price(Provider::Gemini, model, meter),
                    dollars(price_of),
                    "{model} {meter:?}"
                );
            }
        }
        // A 2K picture, before the thinking.
        let two_k = |model: &str, image_tokens| {
            RateTable::new(default_rates().to_vec()).price(
                Provider::Gemini,
                model,
                &Metered {
                    image_tokens,
                    ..Metered::default()
                },
            )
        };
        assert_eq!(
            two_k(bardo_ai::gemini::IMAGE_MODEL, 1_680),
            dollars("0.0504")
        );
        assert_eq!(
            two_k(bardo_ai::gemini::NANO_BANANA_PRO, 1_120),
            dollars("0.1344")
        );
    }

    #[test]
    fn the_built_in_rates_price_google_transcription_by_the_minute_and_lyria_by_the_track() {
        // #569: a minute heard at US$ 0.0032; a track at US$ 0.10, whatever
        // its length.
        let dollars = |text| Some(Money::parse(text).unwrap());
        let table = RateTable::new(default_rates().to_vec());
        assert_eq!(
            table.price(
                Provider::Gemini,
                bardo_ai::gemini_transcribe::MODEL,
                &Metered::audio_seconds(60),
            ),
            dollars("0.0032")
        );
        assert_eq!(
            table.price(
                Provider::Gemini,
                bardo_ai::lyria::MODEL,
                &Metered::tracks(1)
            ),
            dollars("0.10")
        );
        // Nothing else of Lyria's is priced: a track's length costs nothing.
        assert_eq!(
            price(
                Provider::Gemini,
                bardo_ai::lyria::MODEL,
                Meter::AudioSeconds
            ),
            None
        );
    }

    #[test]
    fn the_built_in_rates_price_google_clips_by_model_and_resolution() {
        let per_second = |model: &str| price(Provider::Gemini, model, Meter::VideoSeconds);
        let dollars = |text| Some(Money::parse(text).unwrap());
        // $12.00 per million output tokens: 5,792 a second at 720p and
        // 8,688 a second at 1080p.
        for (model, expected) in [
            ("gemini-omni-1.2-flash/720p", "0.069504"),
            ("gemini-omni-1.2-flash/1080p", "0.104256"),
        ] {
            assert_eq!(per_second(model), dollars(expected), "{model}");
        }
        let ten_seconds = RateTable::new(default_rates().to_vec()).price(
            Provider::Gemini,
            bardo_ai::google_clips::DEFAULT_MODEL,
            &Metered::video_seconds(10),
        );
        assert_eq!(ten_seconds, dollars("0.69504"), "Google says about $0.70");
        // Veo is shut down: nothing calls it. An Omni 1.1 clip already
        // being made when Bardo moved to 1.2 is billed at 1.1's price.
        for gone in bardo_ai::google_clips::retired() {
            let expected = match gone.id.model() {
                "gemini-omni-1.1-flash/720p" => dollars("0.10136"),
                _ => None,
            };
            assert_eq!(per_second(gone.id.model()), expected, "{}", gone.id);
        }
        for model in bardo_ai::google_clips::models() {
            assert!(per_second(model.id.model()).is_some(), "{}", model.id);
        }
    }

    #[test]
    fn a_rate_file_says_what_is_wrong() {
        assert!(parse_rates("[claude.\"m\"]\ninput_tokens = \"4\"").is_ok());
        for broken in [
            "[nobody.\"m\"]\ninput_tokens = \"1\"",
            "[claude.\"m\"]\ncredits = \"1\"",
            "[claude.\"m\"]\ninput_tokens = 4.0",
            "[claude.\"m\"]\ninput_tokens = \"four\"",
            "[youtube-data.\"m\"]\ninput_tokens = \"1\"",
            "claude = 1",
        ] {
            assert!(parse_rates(broken).is_err(), "{broken}");
        }
    }

    fn spend(provider: Provider, spent: u64, budget: Option<u64>) -> ProviderSpend {
        let budget = budget.map(|cents| Budget {
            provider,
            monthly: Money::from_cents(cents),
        });
        let spent = Money::from_cents(spent);
        ProviderSpend {
            provider,
            spent,
            project_keys: Money::ZERO,
            budget: budget.map(|b| b.monthly),
            level: budget.map(|b| b.level(spent, Money::ZERO)),
            percent: budget.map(|b| b.percent_used(spent)),
        }
    }

    fn view(providers: Vec<ProviderSpend>) -> CostsView {
        CostsView {
            month: Month::new(2026, 10).unwrap(),
            total: providers.iter().map(|p| p.spent).sum(),
            providers,
            projects: Vec::new(),
            deleted_projects: Vec::new(),
            filter: ProjectFilter::All,
            channels: Vec::new(),
            videos: Vec::new(),
            unpriced: Vec::new(),
            rates: Vec::new(),
            project_keys: Vec::new(),
            plan: None,
            chatgpt_plan: None,
            google_plan: None,
        }
    }

    #[test]
    fn a_summary_adds_the_budgets_up_and_lists_the_ones_to_watch() {
        let summary = view(vec![
            spend(Provider::Claude, 60, Some(2_000)),
            spend(Provider::ElevenLabs, 168, Some(150)),
            spend(Provider::Gemini, 731, Some(800)),
            spend(Provider::Higgsfield, 0, None),
            spend(Provider::TypeSafe, 0, None),
        ])
        .summary();
        assert_eq!(summary.total, Money::from_cents(959));
        assert_eq!(summary.providers_used, 3);
        assert_eq!(summary.budgets, 3);
        assert_eq!(
            summary.budget_percent,
            Some(32),
            "959 of 2950, rounded down"
        );
        assert_eq!(
            alerts(&summary),
            [
                (Provider::ElevenLabs, KeyPayer::App, BudgetLevel::Reached),
                (Provider::Gemini, KeyPayer::App, BudgetLevel::Warning),
            ]
        );
        assert_eq!(summary.level(), BudgetLevel::Reached);
    }

    fn alerts(summary: &SpendSummary) -> Vec<(Provider, KeyPayer, BudgetLevel)> {
        let of = |a: &BudgetStanding| (a.provider, a.paid_by, a.level);
        summary.alerts.iter().map(of).collect()
    }

    #[test]
    fn what_a_projects_key_paid_is_not_in_the_apps_figure() {
        // $14.45 with the provider, $6.55 of it by a project's key, against
        // the app's $10: the app paid $7.90, 79% of it (#873).
        let ten = Budget {
            provider: Provider::Claude,
            monthly: Money::from_cents(1_000),
        };
        let own = Money::from_cents(655);
        let claude = ProviderSpend {
            spent: Money::from_cents(1_445),
            project_keys: own,
            ..spend(Provider::Claude, 790, Some(1_000))
        };
        assert_eq!(claude.by_app(), Money::from_cents(790));
        assert_eq!(claude.percent, Some(ten.percent_used(claude.by_app())));

        let project = ProjectId::new();
        let eight = Budget {
            provider: Provider::Claude,
            monthly: Money::from_cents(800),
        };
        let mut view = view(vec![claude, spend(Provider::Gemini, 2_860, Some(3_200))]);
        view.project_keys = vec![ProjectKeySpend {
            project,
            name: Some("Archives".into()),
            color: None,
            provider: Provider::Claude,
            saved: true,
            spent: own,
            budget: Some(eight.monthly),
            level: Some(eight.level(own, Money::ZERO)),
            percent: Some(eight.percent_used(own)),
        }];
        // The rows of both tables add up to the month.
        let rows: Money = view.providers.iter().map(ProviderSpend::by_app).sum();
        assert_eq!(rows.saturating_add(own), view.total);

        // The project's budget is counted with the app's.
        let summary = view.summary();
        assert_eq!(summary.budgets, 3);
        assert_eq!(
            alerts(&summary),
            [
                (Provider::Gemini, KeyPayer::App, BudgetLevel::Warning),
                (
                    Provider::Claude,
                    KeyPayer::Project(project),
                    BudgetLevel::Warning
                ),
            ]
        );
        assert_eq!(summary.alerts[1].spent, own);
        assert_eq!(summary.budget_percent, Some(86), "43.05 of 50");
    }

    #[test]
    fn a_provider_is_unused_without_spending_a_budget_or_an_unpriced_call() {
        let by_project = ProviderSpend {
            project_keys: Money::from_cents(100),
            ..spend(Provider::OpenAi, 100, None)
        };
        let mut view = view(vec![
            spend(Provider::Claude, 60, None),
            by_project,
            spend(Provider::Gemini, 0, Some(800)),
            spend(Provider::Higgsfield, 0, None),
            spend(Provider::Kling, 0, None),
        ]);
        view.unpriced = vec![(Provider::Higgsfield, "clip-fixture".into())];
        let unused: Vec<Provider> = view
            .providers
            .iter()
            .filter(|spend| view.is_unused(spend))
            .map(|spend| spend.provider)
            .collect();
        assert_eq!(unused, [Provider::Kling]);
    }

    #[test]
    fn a_summary_without_budgets_has_no_percentage_or_alerts() {
        let summary = view(vec![spend(Provider::Claude, 120, None)]).summary();
        assert_eq!(summary.budget_percent, None);
        assert!(summary.alerts.is_empty());
        assert_eq!(summary.level(), BudgetLevel::Under);
        assert_eq!(summary.providers_used, 1);
    }

    #[test]
    fn an_estimate_sums_its_providers_and_takes_the_worst_level() {
        let estimate = SpendEstimate {
            providers: vec![
                ProviderEstimate {
                    provider: Provider::Claude,
                    amount: Some(Money::from_cents(5)),
                    spent: Money::ZERO,
                    budget: Some(Money::from_cents(500)),
                    level: Some(BudgetLevel::Warning),
                    paid_by: KeyPayer::App,
                    at_most: false,
                },
                ProviderEstimate {
                    provider: Provider::TypeSafe,
                    amount: None,
                    spent: Money::ZERO,
                    budget: None,
                    level: None,
                    paid_by: KeyPayer::App,
                    at_most: false,
                },
            ],
            cap: None,
            unpriced: vec![(Provider::TypeSafe, "jev-next".into())],
        };
        assert_eq!(estimate.total(), Money::from_cents(5));
        assert!(estimate.is_partial());
        assert_eq!(estimate.level(), BudgetLevel::Warning);
        assert_eq!(estimate.near_budget().count(), 1);
        assert_eq!(estimate.over_budget().count(), 0);
        assert!(estimate.asks(), "a price nobody knows is asked about");
        assert_eq!(SpendEstimate::default().level(), BudgetLevel::Under);
        assert!(!SpendEstimate::default().asks());
    }

    /// A paid call's failure when its request was sent and no answer came.
    pub(crate) fn lost_answer() -> ProviderFailure {
        ProviderFailure::new(
            ProviderFailureKind::AnswerLost,
            "no answer came back, so the provider may have done and billed the work (timeout: global)",
        )
    }

    /// The one record of `purpose` in Costs, priced: what a lost answer
    /// leaves there.
    pub(crate) fn only_cost(
        costs: &dyn CostRepository,
        owner: ProfileId,
        purpose: CostPurpose,
    ) -> CostRecord {
        let mut records = costs.recent_costs(owner, purpose, 10).unwrap();
        assert_eq!(records.len(), 1, "one {purpose} record: {records:?}");
        let record = records.remove(0);
        assert!(record.cost.amount() > Money::ZERO, "priced: {record:?}");
        record
    }

    /// What a failed paid call leaves in Costs, and whether the queue makes
    /// it again (ADR-0030).
    mod failed_calls {
        use std::time::Duration;

        use bardo_domain::{
            BilledUse, JobFailureKind, JobState, TokenUsage, VideoProject, VideoProjectId,
        };

        use super::*;
        use crate::scenes::tests::{Harness, done, wait_done};

        fn lost() -> ProviderFailure {
            lost_answer()
        }

        fn costs(h: &Harness, project: VideoProjectId, purpose: CostPurpose) -> Vec<CostRecord> {
            h.db.project_costs(project)
                .unwrap()
                .into_iter()
                .filter(|record| record.purpose == purpose)
                .collect()
        }

        #[test]
        fn a_paid_call_whose_answer_is_lost_is_made_once_and_recorded_as_an_estimate() {
            let h = Harness::new();
            let app = h.start();
            let project = h.narrated_project(&app);
            let before = h.text.requests().len();
            *h.text.failure.lock().unwrap() = Some(lost());

            let id = app
                .plan_scenes(project.id, false, BudgetConsent::Confirmed)
                .unwrap();
            let job = wait_done(&app, id);

            assert_eq!(job.state(), JobState::Failed);
            assert_eq!(job.attempts(), 1, "the queue allows two");
            let failure = job.failure().unwrap();
            assert_eq!(failure.kind, JobFailureKind::AnswerLost);
            assert!(failure.detail.starts_with("Claude: no answer came back"));
            let asked = h.text.requests();
            assert_eq!(asked.len() - before, 1, "one click, one call");

            let records = costs(&h, project.id, CostPurpose::ScenePlan);
            assert_eq!(records.len(), 1, "what it may have cost is in Costs");
            let record = &records[0];
            assert_eq!(record.provider, Provider::Claude);
            assert_eq!(record.model, bardo_ai::claude::MODEL);
            assert_eq!(record.job, Some(id));
            assert_eq!(record.channel, project.channel);
            // The prompt is known; the answer is what a plan of this
            // narration usually takes, thought included.
            let request = asked.last().unwrap();
            let chars = request.instructions.chars().count() + request.prompt.chars().count();
            let narration = app.narrations.narration(project.id).unwrap().unwrap();
            assert_eq!(
                record.usage,
                Metered {
                    input_tokens: (chars as u64).div_ceil(4),
                    output_tokens: bardo_domain::ScenePlanSize::of(&narration)
                        .output_tokens_usually(),
                    ..Metered::default()
                }
            );
            assert!(
                matches!(record.cost, Cost::Estimated(amount) if amount > Money::ZERO),
                "{:?}",
                record.cost
            );
        }

        #[test]
        fn a_paid_call_that_never_left_is_still_retried_and_costs_nothing() {
            let h = Harness::new();
            let app = h.start();
            let project = h.narrated_project(&app);
            let before = h.text.requests().len();
            *h.text.failure.lock().unwrap() = Some(ProviderFailure::new(
                ProviderFailureKind::Unreachable,
                "host not found",
            ));

            let id = app
                .plan_scenes(project.id, false, BudgetConsent::Confirmed)
                .unwrap();
            let job = wait_done(&app, id);

            assert_eq!(job.state(), JobState::Failed);
            assert_eq!(
                job.failure().unwrap().kind,
                JobFailureKind::ProviderUnavailable
            );
            assert_eq!(h.text.requests().len() - before, 2, "every attempt");
            assert!(costs(&h, project.id, CostPurpose::ScenePlan).is_empty());
        }

        #[test]
        fn an_answer_cut_at_the_token_limit_is_recorded_from_its_usage() {
            let h = Harness::new();
            let app = h.start();
            let project = h.narrated_project(&app);
            let usage = TokenUsage {
                input_tokens: 412,
                output_tokens: 16_000,
                cached_input_tokens: 0,
            };
            *h.text.failure.lock().unwrap() = Some(
                ProviderFailure::new(
                    ProviderFailureKind::Unexpected,
                    "the answer was cut at the token limit",
                )
                .billed("claude-opus-5-6", usage.into()),
            );

            let id = app
                .plan_scenes(project.id, false, BudgetConsent::Confirmed)
                .unwrap();
            let job = wait_done(&app, id);

            assert_eq!(
                job.failure().unwrap().kind,
                JobFailureKind::UnexpectedAnswer
            );
            let records = costs(&h, project.id, CostPurpose::ScenePlan);
            assert_eq!(records.len(), 1);
            assert_eq!(records[0].model, "claude-opus-5-6");
            assert_eq!(records[0].usage, Metered::from(usage));
            assert_eq!(records[0].job, Some(id));
        }

        fn script_costs(h: &Harness, project: &VideoProject) -> usize {
            costs(h, project.id, CostPurpose::Script).len()
        }

        #[test]
        fn a_script_in_flight_when_the_app_closes_is_not_asked_again_and_is_in_costs() {
            use std::sync::atomic::Ordering;
            let h = Harness {
                closing_wait: Some(Duration::from_millis(20)),
                ..Harness::new()
            };
            let app = h.start();
            let project = crate::scenes::tests::project(&app);
            let before = h.text.requests().len();
            h.text.hang.store(true, Ordering::SeqCst);
            let id = app
                .generate_script(project.id, BudgetConsent::Confirmed)
                .unwrap();
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            while !h.text.hanging.load(Ordering::SeqCst) {
                assert!(std::time::Instant::now() < deadline, "never asked");
                std::thread::sleep(Duration::from_millis(2));
            }
            // Bardo closes while Claude works on the script.
            drop(app);

            // The cut-short call stays open: its process is gone.
            let app = h.start();
            let job = wait_done(&app, id);
            assert_eq!(
                h.text.requests().len() - before,
                1,
                "asked again with no click"
            );
            assert_eq!(job.state(), JobState::Failed);
            assert_eq!(job.attempts(), 1);
            let failure = job.failure().unwrap();
            assert_eq!(failure.kind, JobFailureKind::AnswerLost);
            assert_eq!(
                failure.detail,
                "Claude: Bardo closed before the answer came back"
            );
            let records = costs(&h, project.id, CostPurpose::Script);
            assert_eq!(records.len(), 1, "what it may have cost is in Costs");
            assert_eq!(records[0].job, Some(id));
            assert_eq!(records[0].channel, project.channel);
            assert_eq!(records[0].provider, Provider::Claude);
            assert!(records[0].usage.output_tokens > 0, "{:?}", records[0].usage);

            // The user's retry asks for it, once.
            app.retry_job(id).unwrap();
            done(&app, id);
            assert_eq!(h.text.requests().len() - before, 2);
            assert_eq!(job_of(&app, id).paid_call(), None);
            h.text.release.store(true, Ordering::SeqCst);
        }

        fn job_of(app: &crate::Bardo, id: bardo_domain::JobId) -> bardo_domain::Job {
            app.jobs().into_iter().find(|job| job.id() == id).unwrap()
        }

        #[test]
        fn the_note_of_a_paid_call_goes_with_its_answer() {
            let h = Harness {
                closing_wait: Some(Duration::from_millis(20)),
                ..Harness::new()
            };
            let app = h.start();
            let project = crate::scenes::tests::project(&app);
            let id = app
                .generate_script(project.id, BudgetConsent::Confirmed)
                .unwrap();
            done(&app, id);
            let job = job_of(&app, id);
            assert_eq!(job.paid_call(), None, "the note goes with the answer");
            assert_eq!(script_costs(&h, &project), 1);
        }

        #[test]
        fn a_lost_script_is_in_costs_and_a_refused_one_is_not() {
            let h = Harness::new();
            let app = h.start();
            let project = crate::scenes::tests::project(&app);
            *h.text.failure.lock().unwrap() = Some(ProviderFailure::new(
                ProviderFailureKind::Rejected,
                "invalid x-api-key",
            ));
            let refused = wait_done(
                &app,
                app.generate_script(project.id, BudgetConsent::Confirmed)
                    .unwrap(),
            );
            assert_eq!(refused.state(), JobState::Failed);
            assert_eq!(script_costs(&h, &project), 0, "it started nothing");

            *h.text.failure.lock().unwrap() = Some(lost());
            let failed = wait_done(
                &app,
                app.generate_script(project.id, BudgetConsent::Confirmed)
                    .unwrap(),
            );
            assert_eq!(failed.failure().unwrap().kind, JobFailureKind::AnswerLost);
            assert_eq!(script_costs(&h, &project), 1);

            // An answer that reports no usage says nothing of its cost.
            *h.text.failure.lock().unwrap() = Some(
                ProviderFailure::new(ProviderFailureKind::Unexpected, "no text in the answer")
                    .billed("claude-opus-5-6", Metered::default()),
            );
            wait_done(
                &app,
                app.generate_script(project.id, BudgetConsent::Confirmed)
                    .unwrap(),
            );
            assert_eq!(
                script_costs(&h, &project),
                1,
                "nothing known, nothing recorded"
            );
        }

        #[test]
        fn a_lost_answer_is_estimated_from_what_such_calls_used_before() {
            let h = Harness::new();
            let app = h.start();
            let project = crate::scenes::tests::project(&app);
            // One script answered, using 4,321 tokens of output.
            *h.text.usage.lock().unwrap() = TokenUsage {
                input_tokens: 900,
                output_tokens: 4_321,
                cached_input_tokens: 0,
            };
            h.answer(crate::scenes::tests::SCRIPT.to_owned());
            done(
                &app,
                app.generate_script(project.id, BudgetConsent::Confirmed)
                    .unwrap(),
            );

            *h.text.failure.lock().unwrap() = Some(lost());
            let id = app
                .generate_script(project.id, BudgetConsent::Confirmed)
                .unwrap();
            wait_done(&app, id);

            let lost = costs(&h, project.id, CostPurpose::Script)
                .into_iter()
                .find(|record| record.job == Some(id))
                .expect("the lost answer's record");
            assert_eq!(lost.usage.output_tokens, 4_321, "as the last script");
            let asked = h.text.requests().pop().unwrap();
            let prompt = asked.instructions.chars().count() + asked.prompt.chars().count();
            assert_eq!(
                lost.usage.input_tokens,
                (prompt as u64).div_ceil(CHARS_PER_TOKEN),
                "the prompt that was sent, not the last one's"
            );
        }

        #[test]
        fn the_months_spend_is_added_up_again_only_after_a_write() {
            let h = Harness::new();
            let app = h.start();
            let project = crate::scenes::tests::project(&app);
            let month = Month::of(bardo_domain::now());
            let claude = |spend: &Spend| spend.paid_by(KeyPayer::App, Provider::Claude);

            // The queue says it is alive now and then, which is a write too.
            let before = (0..100)
                .find_map(|_| {
                    let first = app.cost_book.month_spend(month).unwrap();
                    let second = app.cost_book.month_spend(month).unwrap();
                    Arc::ptr_eq(&first, &second).then_some(second)
                })
                .expect("nothing was written, and it was added up again");

            app.cost_book.record_for_project(
                PaidCall {
                    provider: Provider::Claude,
                    model: "claude-opus-5-6",
                    purpose: CostPurpose::Script,
                    usage: Metered::default(),
                    job: None,
                    reported: Some(Money::from_cents(40)),
                },
                project.id,
            );
            let after = app.cost_book.month_spend(month).unwrap();
            assert_eq!(
                claude(&after),
                claude(&before).saturating_add(Money::from_cents(40))
            );
        }

        #[test]
        fn a_declined_picture_does_not_make_the_next_ones_look_almost_free() {
            let h = Harness::new();
            let app = h.start();
            let project = crate::scenes::tests::project(&app);
            let call = PlannedCall::new(Provider::Gemini, CostPurpose::SceneImage, 1)
                .with_model("gemini-nano-banana-3");
            let before = app.cost_book.typical(&call).unwrap();
            assert!(before.image_tokens > 0);

            // Declined pictures: billed for the words sent, with nothing drawn.
            for _ in 0..ESTIMATE_SAMPLES {
                app.cost_book.record_for_project(
                    PaidCall {
                        provider: Provider::Gemini,
                        model: "gemini-nano-banana-3",
                        purpose: CostPurpose::SceneImage,
                        usage: Metered {
                            input_tokens: 40,
                            ..Metered::default()
                        },
                        job: None,
                        reported: None,
                    },
                    project.id,
                );
            }
            assert_eq!(app.cost_book.typical(&call).unwrap(), before);
        }

        #[test]
        fn a_past_call_the_model_has_no_rate_for_does_not_hide_its_price() {
            let h = Harness::new();
            let app = h.start();
            let project = crate::scenes::tests::project(&app);
            // A take whose provider gave no usage is in Costs by its
            // seconds, on a model billed by its tokens alone.
            app.cost_book.record_for_project(
                PaidCall {
                    provider: Provider::BytePlus,
                    model: "fake-tokens",
                    purpose: CostPurpose::TakeFinal,
                    usage: Metered::video_seconds(5),
                    job: None,
                    reported: Some(Money::from_micros(400_000)),
                },
                project.id,
            );
            let rates = RateTable::new(
                parse_rates("[byteplus.\"fake-tokens\"]\noutput_tokens = \"0.10\"\n").unwrap(),
            );
            let call = PlannedCall::new(Provider::BytePlus, CostPurpose::TakeFinal, 1)
                .with_model("fake-tokens")
                .with_output_tokens(2_000_000);

            let usage = app.cost_book.typical_at(&call, &rates).unwrap();

            assert_eq!(
                usage,
                Metered {
                    output_tokens: 2_000_000,
                    ..Metered::default()
                }
            );
            assert!(rates.price(call.provider, &call.model, &usage).is_some());
            // A model no rate covers stays without a price.
            let nameless = call.clone().with_model("nameless-9");
            let usage = app.cost_book.typical_at(&nameless, &rates).unwrap();
            assert_eq!(
                rates.price(nameless.provider, &nameless.model, &usage),
                None
            );
        }

        #[test]
        fn a_lost_image_stops_the_job_and_is_in_costs() {
            let h = Harness::new();
            let app = h.start();
            let (project, plan) = h.planned_project(&app);
            assert!(plan.scenes().len() > 1);
            *h.images.failure.lock().unwrap() = Some(lost());

            let id = app
                .generate_scene_images(project.id, BudgetConsent::Confirmed)
                .unwrap();
            let job = wait_done(&app, id);

            assert_eq!(job.failure().unwrap().kind, JobFailureKind::AnswerLost);
            assert_eq!(job.attempts(), 1);
            assert_eq!(
                h.images.requests.lock().unwrap().len(),
                1,
                "the other images wait for the user's word"
            );
            let records = costs(&h, project.id, CostPurpose::SceneImage);
            assert_eq!(records.len(), 1);
            assert_eq!(records[0].provider, Provider::Gemini);
            assert_eq!(records[0].model, bardo_ai::gemini::IMAGE_MODEL);
            assert_eq!(records[0].usage.image_tokens, 1_680, "a 2K image");
        }

        #[test]
        fn a_lost_narration_part_is_in_costs_by_its_characters() {
            let h = Harness::new();
            let app = h.start();
            let project = crate::scenes::tests::project(&app);
            h.answer(crate::scenes::tests::SCRIPT.to_owned());
            done(
                &app,
                app.generate_script(project.id, BudgetConsent::Ask).unwrap(),
            );
            *h.speech.failure.lock().unwrap() = Some(lost());

            let id = app
                .generate_narration(
                    project.id,
                    crate::PicturesConsent::Ask,
                    BudgetConsent::Confirmed,
                )
                .unwrap();
            let job = wait_done(&app, id);

            assert_eq!(job.failure().unwrap().kind, JobFailureKind::AnswerLost);
            let sent = h.speech.requests();
            assert_eq!(sent.len(), 1);
            let records = costs(&h, project.id, CostPurpose::Narration);
            assert_eq!(records.len(), 1);
            assert_eq!(
                records[0].model,
                bardo_domain::NarrationModel::MultilingualV2.code()
            );
            assert_eq!(
                records[0].usage,
                Metered::characters(sent[0].text.chars().count() as u64)
            );

            // The user's Retry is a new request: every request sent, lost
            // or answered, is in Costs once.
            *h.speech.failure.lock().unwrap() = None;
            app.retry_job(id).unwrap();
            let job = wait_done(&app, id);
            assert_eq!(job.state(), JobState::Done, "{:?}", job.failure());
            let sent = h.speech.requests();
            assert!(sent.len() > 1);
            assert_eq!(
                costs(&h, project.id, CostPurpose::Narration).len(),
                sent.len()
            );
        }

        #[test]
        fn a_reading_that_cannot_be_used_is_in_costs_as_billed() {
            let h = Harness::new();
            let app = h.start();
            let project = crate::scenes::tests::project(&app);
            h.answer(crate::scenes::tests::SCRIPT.to_owned());
            done(
                &app,
                app.generate_script(project.id, BudgetConsent::Ask).unwrap(),
            );
            let billed = BilledUse {
                model: "eleven_multilingual_v2".into(),
                usage: Metered::characters(77),
            };
            *h.speech.failure.lock().unwrap() = Some(ProviderFailure {
                billed: Some(Box::new(billed.clone())),
                ..ProviderFailure::new(
                    ProviderFailureKind::Unexpected,
                    "the timings do not line up",
                )
            });

            let id = app
                .generate_narration(
                    project.id,
                    crate::PicturesConsent::Ask,
                    BudgetConsent::Confirmed,
                )
                .unwrap();
            wait_done(&app, id);

            let records = costs(&h, project.id, CostPurpose::Narration);
            assert_eq!(records.len(), 1);
            assert_eq!(records[0].usage, billed.usage);
        }
    }
}
