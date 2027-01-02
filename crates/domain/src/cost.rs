//! What generations cost (PRD stories 39, 51-52): every paid provider call
//! records what the provider counted and what that cost, as the provider
//! reported it or else estimated from a rate table. Spend adds the records
//! up per provider, channel and video.
//!
//! Amounts are US dollars, the currency every provider bills in, kept as
//! whole millionths of a dollar so sums never drift.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::str::FromStr;
use std::sync::Arc;
use std::time::SystemTime;

use crate::{
    ChannelId, JobId, KeyPayer, ProfileId, ProjectBudget, ProjectId, Provider, RepositoryError,
    TokenUsage, VideoProjectId, WorkOrigin,
};

uuid_id!(
    /// Identifies one cost record.
    CostRecordId
);

/// An amount of US dollars, never negative.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Money(u64);

/// Why typed text is not an amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
pub enum MoneyError {
    #[error("the amount is empty")]
    Required,
    #[error("the amount is not a number")]
    Invalid,
    /// `1.000` or `1,000`: a thousand to some, one to others.
    #[error("the amount could be in thousands or in decimals")]
    Ambiguous,
    #[error("the amount has more than six decimal places")]
    TooPrecise,
    #[error("the amount is too large")]
    TooLarge,
}

impl Money {
    pub const ZERO: Money = Money(0);
    /// Millionths of a dollar in a dollar.
    pub const MICROS_PER_DOLLAR: u64 = 1_000_000;
    /// Nobody budgets or prices beyond this; it keeps sums far from
    /// overflowing.
    pub const MAX: Money = Money(1_000_000_000 * Self::MICROS_PER_DOLLAR);

    pub const fn from_micros(micros: u64) -> Self {
        Money(micros)
    }

    pub const fn from_cents(cents: u64) -> Self {
        Money(cents * 10_000)
    }

    pub const fn micros(self) -> u64 {
        self.0
    }

    /// Whole dollars and the millionths left over.
    pub const fn split(self) -> (u64, u64) {
        (
            self.0 / Self::MICROS_PER_DOLLAR,
            self.0 % Self::MICROS_PER_DOLLAR,
        )
    }

    pub fn is_zero(self) -> bool {
        self.0 == 0
    }

    pub fn saturating_add(self, other: Money) -> Money {
        Money(self.0.saturating_add(other.0))
    }

    pub fn saturating_sub(self, other: Money) -> Money {
        Money(self.0.saturating_sub(other.0))
    }

    pub fn times(self, n: u64) -> Money {
        Money(self.0.saturating_mul(n))
    }

    /// Reads an amount as the user typed it: `12`, `0.5`, `3,75`, `$4.20`
    /// or `US$ 4,20`. One `.` or `,` separates the decimals, whatever the
    /// interface's language; thousands separators are not accepted. An
    /// amount that reads both ways (`1,000`, `12.500`) is refused rather
    /// than guessed; `0,125` and `1234.567` read only one way.
    pub fn parse(input: &str) -> Result<Money, MoneyError> {
        let money = Self::read(input)?;
        // What `read` took is digits after an optional "US$".
        let number = input.trim().trim_start_matches(['U', 'S', '$']).trim();
        let thousands = number.split_once(['.', ',']).is_some_and(|(whole, rest)| {
            rest.len() == 3 && matches!(whole.parse(), Ok(1..=999_u64))
        });
        match thousands {
            true => Err(MoneyError::Ambiguous),
            false => Ok(money),
        }
    }

    /// Reads an amount as a provider's answer writes it: a point always
    /// separates the decimals, so `5.040` is five dollars and four cents,
    /// never thousands. A comma is refused.
    pub fn from_decimal(text: &str) -> Result<Money, MoneyError> {
        match text.contains(',') {
            true => Err(MoneyError::Invalid),
            false => Self::read(text),
        }
    }

    /// The amount in `input`, its one `.` or `,` taken for the decimals'.
    fn read(input: &str) -> Result<Money, MoneyError> {
        let text = input.trim();
        let text = text
            .strip_prefix("US$")
            .or_else(|| text.strip_prefix('$'))
            .unwrap_or(text)
            .trim();
        if text.is_empty() {
            return Err(MoneyError::Required);
        }
        let (whole, fraction) = match text.find(['.', ',']) {
            Some(at) => (&text[..at], &text[at + 1..]),
            None => (text, ""),
        };
        let digits = |part: &str| part.chars().all(|c| c.is_ascii_digit());
        if (whole.is_empty() && fraction.is_empty()) || !digits(whole) || !digits(fraction) {
            return Err(MoneyError::Invalid);
        }
        if fraction.len() > 6 {
            return Err(MoneyError::TooPrecise);
        }
        let whole: u64 = if whole.is_empty() {
            0
        } else {
            whole.parse().map_err(|_| MoneyError::TooLarge)?
        };
        let fraction: u64 = format!("{fraction:0<6}")
            .parse()
            .map_err(|_| MoneyError::Invalid)?;
        let micros = whole
            .checked_mul(Self::MICROS_PER_DOLLAR)
            .and_then(|micros| micros.checked_add(fraction))
            .filter(|micros| *micros <= Self::MAX.0)
            .ok_or(MoneyError::TooLarge)?;
        Ok(Money(micros))
    }
}

/// The amount as typed back: dollars with two to six decimals, `12.50`,
/// `0.042`. [`Money::parse`] reads every one back, so three decimals that
/// could pass for thousands get a fourth: `3.1250`.
impl std::fmt::Display for Money {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (whole, fraction) = self.split();
        let mut fraction = format!("{fraction:06}");
        while fraction.len() > 2 && fraction.ends_with('0') {
            fraction.pop();
        }
        if fraction.len() == 3 && (1..=999).contains(&whole) {
            fraction.push('0');
        }
        write!(f, "{whole}.{fraction}")
    }
}

impl std::iter::Sum for Money {
    fn sum<I: Iterator<Item = Money>>(iter: I) -> Self {
        iter.fold(Money::ZERO, Money::saturating_add)
    }
}

/// What a provider counts and charges for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Meter {
    /// Tokens sent: instructions, prompt and inputs.
    InputTokens,
    /// Text tokens written, reasoning included.
    OutputTokens,
    /// Tokens of the images a model drew, priced apart from text.
    ImageTokens,
    /// Characters read aloud.
    Characters,
    /// Seconds of video generated.
    VideoSeconds,
    /// Seconds of audio sent to be timed or transcribed.
    AudioSeconds,
    /// Posts made (X bills each post it creates).
    Posts,
    /// Web searches a model ran while it researched (#274).
    Searches,
    /// Tokens sent that the provider wrote to its prompt cache, priced
    /// above plain input: a research keeps each page it read there.
    CacheWriteTokens,
    /// Tokens sent that the provider read back from its prompt cache,
    /// priced far below plain input.
    CacheReadTokens,
    /// Music tracks composed, by a provider that bills each track whatever
    /// its length (Lyria, #569).
    Tracks,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown meter: {0}")]
pub struct UnknownMeter(pub String);

impl Meter {
    pub const ALL: [Meter; 11] = [
        Meter::InputTokens,
        Meter::OutputTokens,
        Meter::ImageTokens,
        Meter::Characters,
        Meter::VideoSeconds,
        Meter::AudioSeconds,
        Meter::Posts,
        Meter::Searches,
        Meter::CacheWriteTokens,
        Meter::CacheReadTokens,
        Meter::Tracks,
    ];

    /// Stable identifier for storage and the rate file. Never change one.
    pub fn code(self) -> &'static str {
        match self {
            Meter::InputTokens => "input_tokens",
            Meter::OutputTokens => "output_tokens",
            Meter::ImageTokens => "image_tokens",
            Meter::Characters => "characters",
            Meter::VideoSeconds => "video_seconds",
            Meter::AudioSeconds => "audio_seconds",
            Meter::Posts => "posts",
            Meter::Searches => "searches",
            Meter::CacheWriteTokens => "cache_write_tokens",
            Meter::CacheReadTokens => "cache_read_tokens",
            Meter::Tracks => "tracks",
        }
    }

    /// How many units a price is for, as providers publish them: tokens
    /// per million, characters and searches per thousand, video per
    /// second, audio per hour, posts and tracks one by one.
    pub fn units_per_price(self) -> u64 {
        match self {
            Meter::InputTokens
            | Meter::OutputTokens
            | Meter::ImageTokens
            | Meter::CacheWriteTokens
            | Meter::CacheReadTokens => 1_000_000,
            Meter::Characters | Meter::Searches => 1_000,
            Meter::VideoSeconds | Meter::Posts | Meter::Tracks => 1,
            Meter::AudioSeconds => 3_600,
        }
    }
}

impl FromStr for Meter {
    type Err = UnknownMeter;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Meter::ALL
            .into_iter()
            .find(|meter| meter.code() == s)
            .ok_or_else(|| UnknownMeter(s.to_owned()))
    }
}

/// What one provider call used, per meter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Metered {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub image_tokens: u64,
    pub characters: u64,
    pub video_seconds: u64,
    pub audio_seconds: u64,
    pub posts: u64,
    pub searches: u64,
    pub cache_write_tokens: u64,
    pub cache_read_tokens: u64,
    pub tracks: u64,
}

impl Metered {
    pub fn characters(characters: u64) -> Self {
        Metered {
            characters,
            ..Metered::default()
        }
    }

    pub fn video_seconds(video_seconds: u64) -> Self {
        Metered {
            video_seconds,
            ..Metered::default()
        }
    }

    pub fn audio_seconds(audio_seconds: u64) -> Self {
        Metered {
            audio_seconds,
            ..Metered::default()
        }
    }

    pub fn posts(posts: u64) -> Self {
        Metered {
            posts,
            ..Metered::default()
        }
    }

    pub fn tracks(tracks: u64) -> Self {
        Metered {
            tracks,
            ..Metered::default()
        }
    }

    pub fn get(&self, meter: Meter) -> u64 {
        match meter {
            Meter::InputTokens => self.input_tokens,
            Meter::OutputTokens => self.output_tokens,
            Meter::ImageTokens => self.image_tokens,
            Meter::Characters => self.characters,
            Meter::VideoSeconds => self.video_seconds,
            Meter::AudioSeconds => self.audio_seconds,
            Meter::Posts => self.posts,
            Meter::Searches => self.searches,
            Meter::CacheWriteTokens => self.cache_write_tokens,
            Meter::CacheReadTokens => self.cache_read_tokens,
            Meter::Tracks => self.tracks,
        }
    }

    fn set(&mut self, meter: Meter, value: u64) {
        match meter {
            Meter::InputTokens => self.input_tokens = value,
            Meter::OutputTokens => self.output_tokens = value,
            Meter::ImageTokens => self.image_tokens = value,
            Meter::Characters => self.characters = value,
            Meter::VideoSeconds => self.video_seconds = value,
            Meter::AudioSeconds => self.audio_seconds = value,
            Meter::Posts => self.posts = value,
            Meter::Searches => self.searches = value,
            Meter::CacheWriteTokens => self.cache_write_tokens = value,
            Meter::CacheReadTokens => self.cache_read_tokens = value,
            Meter::Tracks => self.tracks = value,
        }
    }

    /// The tokens in and out, as provenance records them: drawn images
    /// count as output, and tokens that went through the provider's cache
    /// were sent all the same.
    pub fn tokens(&self) -> TokenUsage {
        TokenUsage {
            input_tokens: self
                .input_tokens
                .saturating_add(self.cache_write_tokens)
                .saturating_add(self.cache_read_tokens),
            cached_input_tokens: self.cache_read_tokens,
            output_tokens: self.output_tokens.saturating_add(self.image_tokens),
        }
    }

    /// Each meter's average over `samples`, rounded up; `None` without
    /// samples.
    pub fn mean(samples: &[Metered]) -> Option<Metered> {
        let n = samples.len() as u64;
        if n == 0 {
            return None;
        }
        let mut mean = Metered::default();
        for meter in Meter::ALL {
            let sum: u64 = samples.iter().map(|sample| sample.get(meter)).sum();
            mean.set(meter, sum.div_ceil(n));
        }
        Some(mean)
    }

    /// This usage `n` times over.
    pub fn times(&self, n: u64) -> Metered {
        let mut times = *self;
        for meter in Meter::ALL {
            times.set(meter, self.get(meter).saturating_mul(n));
        }
        times
    }
}

/// Tokens read from the cache are priced as cache reads, and the rest of
/// what was sent as plain input.
impl From<TokenUsage> for Metered {
    fn from(usage: TokenUsage) -> Self {
        let cached = usage.cached_input_tokens.min(usage.input_tokens);
        Metered {
            input_tokens: usage.input_tokens - cached,
            cache_read_tokens: cached,
            output_tokens: usage.output_tokens,
            ..Metered::default()
        }
    }
}

/// Why a rate cannot be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
pub enum RateFieldError {
    #[error("the model name is too long")]
    ModelTooLong,
    #[error("the model name has spaces")]
    ModelHasSpaces,
    #[error("{0}")]
    Price(MoneyError),
    /// The provider is free (a quota, not money).
    #[error("the provider is not paid")]
    NotPaid,
}

/// The price of one meter for a provider's models: every model whose name
/// starts with `model` (an empty `model` covers all the provider's models).
/// The most specific rate wins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rate {
    pub provider: Provider,
    pub model: String,
    pub meter: Meter,
    /// For `meter.units_per_price()` units.
    pub price: Money,
}

impl Rate {
    pub const MAX_MODEL_CHARS: usize = 100;

    /// A rate as the user typed it.
    pub fn new(
        provider: Provider,
        model: &str,
        meter: Meter,
        price: &str,
    ) -> Result<Rate, RateFieldError> {
        if !provider.is_paid() {
            return Err(RateFieldError::NotPaid);
        }
        let model = model.trim();
        if model.chars().count() > Self::MAX_MODEL_CHARS {
            return Err(RateFieldError::ModelTooLong);
        }
        if model.chars().any(char::is_whitespace) {
            return Err(RateFieldError::ModelHasSpaces);
        }
        Ok(Rate {
            provider,
            model: model.to_owned(),
            meter,
            price: Money::parse(price).map_err(RateFieldError::Price)?,
        })
    }

    fn covers(&self, provider: Provider, model: &str) -> bool {
        self.provider == provider && model.starts_with(&self.model)
    }

    fn same_key(&self, other: &Rate) -> bool {
        self.provider == other.provider && self.model == other.model && self.meter == other.meter
    }

    /// What `quantity` units cost, rounded to the nearest millionth.
    pub fn charge(&self, quantity: u64) -> Money {
        let units = u128::from(self.meter.units_per_price());
        let micros = (u128::from(quantity) * u128::from(self.price.micros()) + units / 2) / units;
        Money(u64::try_from(micros).unwrap_or(u64::MAX))
    }
}

/// Prices per provider, model and meter.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RateTable {
    rates: Vec<Rate>,
}

impl RateTable {
    pub fn new(rates: Vec<Rate>) -> Self {
        Self { rates }
    }

    /// The built-in `defaults` with the user's `changes` in place: a change
    /// replaces the default for the same provider, model and meter, and
    /// adds a rate where there is none.
    pub fn with_changes(defaults: &[Rate], changes: &[Rate]) -> Self {
        let mut rates: Vec<Rate> = defaults
            .iter()
            .filter(|default| !changes.iter().any(|change| change.same_key(default)))
            .cloned()
            .collect();
        rates.extend(changes.iter().cloned());
        rates.sort_by(|a, b| (a.provider, &a.model, a.meter).cmp(&(b.provider, &b.model, b.meter)));
        Self { rates }
    }

    pub fn rates(&self) -> &[Rate] {
        &self.rates
    }

    /// The rate `model` of `provider` pays for `meter`: the one with the
    /// longest matching model name.
    pub fn rate(&self, provider: Provider, model: &str, meter: Meter) -> Option<&Rate> {
        self.rates
            .iter()
            .filter(|rate| rate.meter == meter && rate.covers(provider, model))
            .max_by_key(|rate| rate.model.len())
    }

    /// What `usage` costs on `model`, or `None` when a meter it used has no
    /// rate.
    pub fn price(&self, provider: Provider, model: &str, usage: &Metered) -> Option<Money> {
        // A provider that costs no money (the Claude plan, paid by the
        // month) prices every use at nothing, rate or not.
        if !provider.is_paid() {
            return Some(Money::ZERO);
        }
        Meter::ALL
            .into_iter()
            .filter(|meter| usage.get(*meter) > 0)
            .map(|meter| {
                self.rate(provider, model, meter)
                    .map(|rate| rate.charge(usage.get(meter)))
            })
            .sum()
    }
}

/// What a call cost, and how that is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cost {
    /// The provider said what it charged.
    Reported(Money),
    /// Priced from the rate table when it happened.
    Estimated(Money),
    /// No rate covered what it used, so it counts as nothing until one is
    /// added.
    Unpriced,
}

impl Cost {
    /// The provider's figure when it gave one, else the rate table's.
    pub fn of(
        reported: Option<Money>,
        rates: &RateTable,
        provider: Provider,
        model: &str,
        usage: &Metered,
    ) -> Cost {
        match reported {
            Some(amount) => Cost::Reported(amount),
            None => rates
                .price(provider, model, usage)
                .map_or(Cost::Unpriced, Cost::Estimated),
        }
    }

    pub fn amount(&self) -> Money {
        match self {
            Cost::Reported(amount) | Cost::Estimated(amount) => *amount,
            Cost::Unpriced => Money::ZERO,
        }
    }
}

/// What a paid call was for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CostPurpose {
    /// Claude proposing themes for a niche.
    ThemeIdeas,
    /// The decision engine ranking themes.
    ThemeRanking,
    Script,
    Narration,
    /// Claude splitting the narration into scenes with image prompts.
    ScenePlan,
    SceneImage,
    /// A video provider animating a scene's image.
    SceneClip,
    /// A video provider making a bridge over a cut in the editor (#363).
    BridgeClip,
    /// A provider timing the words of a narration the user recorded.
    NarrationAlignment,
    /// Claude writing the prompt for a video's music.
    MusicPrompt,
    /// A provider composing a video's music (#169).
    Music,
    /// Claude writing each network's title, description and tags.
    Metadata,
    /// The decision engine picking which of a video's titles goes in the
    /// field (#861).
    TitlePick,
    /// The decision engine scoring cut points in the editor.
    CutSuggestions,
    /// A short sentence read to hear a persona's voice and presets.
    VoiceSample,
    /// A post Bardo made on a network that bills each one (X).
    Post,
    /// Claude writing a YouTube thumbnail's text and background prompt.
    Thumbnail,
    /// The image provider drawing a YouTube thumbnail's background.
    ThumbnailImage,
    /// Claude writing a long video's YouTube chapters.
    Chapters,
    /// Claude writing a persona look's prompt, and the image provider
    /// drawing it (#188).
    PersonaLook,
    /// Speech-to-text checking that a capture's speech follows the script
    /// (#189).
    ScriptCheck,
    /// A capture's speech converted into the persona's voice (#189).
    VoiceChange,
    /// A capture's speech cleaned of every other sound, in the user's own
    /// voice (#189).
    VoiceIsolation,
    /// Claude writing a take's prompt for its take model (#192).
    TakePrompt,
    /// A take model making a take's draft at its cheap tier (#192).
    TakeDraft,
    /// A take model making a take's final at 1080p (#192).
    TakeFinal,
    /// A take model making a capture's few-second test take at its
    /// cheapest tier (#243).
    TakeTest,
    /// Claude reading a product's page and the web about it (#274). Paid
    /// per run and under no channel: every video of the product reuses it.
    ProductResearch,
    /// Claude writing a product's sheet from its brief and the research
    /// notes (#274).
    ProductSheet,
    /// Claude proposing ad angles for a product and a channel (#275).
    AdAngles,
    /// The decision engine ranking ad angles (#275).
    AdAngleRanking,
    /// Claude checking an ad script's statements about the product
    /// against the claims of its Brief stage (#276).
    ClaimsCheck,
    /// The image provider drawing a backdrop for an ad's product shots
    /// (#285).
    ShotBackdrop,
    /// Claude writing a concept image's prompt for a product of kind
    /// *idea*, and the image provider drawing it (#280).
    ProductConcept,
    /// The image provider drawing a world character's reference picture
    /// from the World screen (#337), under the character's project.
    WorldPicture,
    /// The image provider drawing a pose or a mouth of a world character's
    /// pose sheet (#823), under the character's project.
    PoseSheet,
    /// Claude answering the user's request about a scene in its scene chat
    /// (#368), with the scene's image attached.
    SceneChat,
    /// The text model writing a scene's motion guide and checking it on
    /// its contact sheet (#625).
    MotionGuide,
    /// The *Scene writing* model writing the page of a custom scene, its
    /// frames being checked and the page corrected (#741): every call of a
    /// writing.
    CustomScenes,
    /// The same model writing the script of a 3D scene, its frames being
    /// checked and the script corrected (#736).
    ThreeDScenes,
    /// A video provider editing a scene's clip from its scene chat (#370).
    ClipEdit,
    /// A video provider making a scene's cheap draft clip (#604).
    ClipDraft,
    /// A video provider finishing or upscaling an approved draft into the
    /// scene's final clip (#604).
    ClipFinal,
    /// The analysis model reading a reference video of a learned style
    /// (#384), under the style's project and no video.
    StyleAnalysis,
    /// Claude writing a learned style from its analyses (#385), under the
    /// style's project and no video.
    StyleWriting,
    /// Claude answering a question about using Bardo (Ask Bardo, #421),
    /// with the app's key and for no project, channel or video.
    Help,
    /// Claude researching a video's topic on the web for its dossier, one
    /// pass at a time, and planning the questions and media terms after
    /// the first pass (#436), under the video.
    DossierResearch,
    /// Claude writing a dossier's entries from a run's notes (#436), under
    /// the video.
    DossierWriting,
    /// Claude writing a dossier's story bible, its fiction (#437), under
    /// the video.
    StoryBible,
    /// Claude checking a video's script against the confirmed entries of
    /// its dossier (#438), under the video.
    DossierCheck,
    /// The model that does the AI checks reviewing how a video's script
    /// reads (#790), under the video.
    ScriptReview,
    /// The model that does the AI checks reading a batch of a video's
    /// drawn pictures (#791), under the video.
    PictureReview,
    /// The model that does the AI checks reading a batch of a video's scene
    /// plan before its pictures are drawn (#793), under the video.
    ScenePlanReview,
    /// The model that does the AI checks reading frames of a batch of a
    /// video's clips (#792), under the video.
    ClipReview,
    /// The model that does the AI checks reading the entries a research
    /// wrote beside its notes (#794), under the video.
    DossierReview,
    /// Hearing a narration to compare it with its script (#795).
    NarrationReview,
    /// The model that does the AI checks reviewing a video's post texts,
    /// with its thumbnail and chapters (#796), under the video.
    PostTextsReview,
    /// A model with vision reading a batch of a dossier's media
    /// candidates' thumbnails (#441), under the video.
    MediaReview,
    /// A transcription provider writing down what is said and heard in a
    /// source video (#706), under its channel, or its project alone.
    SourceReading,
    /// A text model proposing the highlights of an hour of a source video
    /// (#707), under its channel, or its project alone.
    HighlightFinding,
    /// The decision engine scoring the highlights found (#707), under the
    /// same.
    HighlightRanking,
    /// The text provider writing what a narrator says around a highlight
    /// (#715). Reading it aloud is narration.
    NarratedPart,
    /// The captions of a highlight in another language (#718).
    CaptionTranslation,
    /// A highlight said in another language, by the minute (#718).
    Dubbing,
}

/// The rate-table model of a post X bills without a link in its text.
pub const X_POST: &str = "post";
/// The rate-table model of a post X bills with a link in its text, at a
/// higher price.
pub const X_POST_WITH_LINK: &str = "post-with-link";

/// The rate-table model of a post on X with `text`: X prices a post with
/// a link apart.
pub fn x_post_model(text: &str) -> &'static str {
    if holds_link(text) {
        X_POST_WITH_LINK
    } else {
        X_POST
    }
}

/// Whether X may read a link in `text`: a word with a scheme, starting
/// with `www.`, or a bare domain (`bardo.app`), which X links too. A word
/// it takes for a domain that X does not makes the estimate higher, never
/// lower.
fn holds_link(text: &str) -> bool {
    text.split_whitespace().any(|word| {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric());
        let lower = word.to_ascii_lowercase();
        if lower.contains("://") || lower.starts_with("www.") {
            return true;
        }
        let host = lower.split('/').next().unwrap_or_default();
        match host.rsplit_once('.') {
            Some((name, tld)) => {
                !name.is_empty()
                    && !host.contains('@')
                    && name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
                    && (2..=24).contains(&tld.len())
                    && tld.chars().all(|c| c.is_ascii_alphabetic())
            }
            None => false,
        }
    })
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown cost purpose: {0}")]
pub struct UnknownCostPurpose(pub String);

impl CostPurpose {
    pub const ALL: [CostPurpose; 64] = [
        CostPurpose::ThemeIdeas,
        CostPurpose::ThemeRanking,
        CostPurpose::Script,
        CostPurpose::Narration,
        CostPurpose::ScenePlan,
        CostPurpose::SceneImage,
        CostPurpose::SceneClip,
        CostPurpose::BridgeClip,
        CostPurpose::NarrationAlignment,
        CostPurpose::MusicPrompt,
        CostPurpose::Music,
        CostPurpose::Metadata,
        CostPurpose::TitlePick,
        CostPurpose::CutSuggestions,
        CostPurpose::VoiceSample,
        CostPurpose::Post,
        CostPurpose::Thumbnail,
        CostPurpose::ThumbnailImage,
        CostPurpose::Chapters,
        CostPurpose::PersonaLook,
        CostPurpose::ScriptCheck,
        CostPurpose::VoiceChange,
        CostPurpose::VoiceIsolation,
        CostPurpose::TakePrompt,
        CostPurpose::TakeDraft,
        CostPurpose::TakeFinal,
        CostPurpose::TakeTest,
        CostPurpose::ProductResearch,
        CostPurpose::ProductSheet,
        CostPurpose::AdAngles,
        CostPurpose::AdAngleRanking,
        CostPurpose::ClaimsCheck,
        CostPurpose::ShotBackdrop,
        CostPurpose::ProductConcept,
        CostPurpose::WorldPicture,
        CostPurpose::PoseSheet,
        CostPurpose::SceneChat,
        CostPurpose::ClipEdit,
        CostPurpose::ClipDraft,
        CostPurpose::ClipFinal,
        CostPurpose::StyleAnalysis,
        CostPurpose::StyleWriting,
        CostPurpose::Help,
        CostPurpose::DossierResearch,
        CostPurpose::DossierWriting,
        CostPurpose::StoryBible,
        CostPurpose::DossierCheck,
        CostPurpose::ScriptReview,
        CostPurpose::PictureReview,
        CostPurpose::ScenePlanReview,
        CostPurpose::ClipReview,
        CostPurpose::DossierReview,
        CostPurpose::NarrationReview,
        CostPurpose::PostTextsReview,
        CostPurpose::MediaReview,
        CostPurpose::MotionGuide,
        CostPurpose::CustomScenes,
        CostPurpose::ThreeDScenes,
        CostPurpose::SourceReading,
        CostPurpose::HighlightFinding,
        CostPurpose::HighlightRanking,
        CostPurpose::NarratedPart,
        CostPurpose::CaptionTranslation,
        CostPurpose::Dubbing,
    ];

    /// Stable identifier for storage. Never change one.
    pub fn code(self) -> &'static str {
        match self {
            CostPurpose::ThemeIdeas => "theme_ideas",
            CostPurpose::ThemeRanking => "theme_ranking",
            CostPurpose::Script => "script",
            CostPurpose::Narration => "narration",
            CostPurpose::ScenePlan => "scene_plan",
            CostPurpose::SceneImage => "scene_image",
            CostPurpose::SceneClip => "scene_clip",
            CostPurpose::BridgeClip => "bridge_clip",
            CostPurpose::NarrationAlignment => "narration_alignment",
            CostPurpose::MusicPrompt => "music_prompt",
            CostPurpose::Music => "music",
            CostPurpose::Metadata => "metadata",
            CostPurpose::TitlePick => "title_pick",
            CostPurpose::CutSuggestions => "cut_suggestions",
            CostPurpose::VoiceSample => "voice_sample",
            CostPurpose::Post => "post",
            CostPurpose::Thumbnail => "thumbnail",
            CostPurpose::ThumbnailImage => "thumbnail_image",
            CostPurpose::Chapters => "chapters",
            CostPurpose::PersonaLook => "persona_look",
            CostPurpose::ScriptCheck => "script_check",
            CostPurpose::VoiceChange => "voice_change",
            CostPurpose::VoiceIsolation => "voice_isolation",
            CostPurpose::TakePrompt => "take_prompt",
            CostPurpose::TakeDraft => "take_draft",
            CostPurpose::TakeFinal => "take_final",
            CostPurpose::TakeTest => "take_test",
            CostPurpose::ProductResearch => "product_research",
            CostPurpose::ProductSheet => "product_sheet",
            CostPurpose::AdAngles => "ad_angles",
            CostPurpose::AdAngleRanking => "ad_angle_ranking",
            CostPurpose::ClaimsCheck => "claims_check",
            CostPurpose::ShotBackdrop => "shot_backdrop",
            CostPurpose::ProductConcept => "product_concept",
            CostPurpose::WorldPicture => "world_picture",
            CostPurpose::PoseSheet => "pose_sheet",
            CostPurpose::SceneChat => "scene_chat",
            CostPurpose::MotionGuide => "motion_guide",
            CostPurpose::CustomScenes => "custom_scenes",
            CostPurpose::ThreeDScenes => "three_d_scenes",
            CostPurpose::ClipEdit => "clip_edit",
            CostPurpose::ClipDraft => "clip_draft",
            CostPurpose::ClipFinal => "clip_final",
            CostPurpose::StyleAnalysis => "style_analysis",
            CostPurpose::SourceReading => "source_reading",
            CostPurpose::HighlightFinding => "highlight_finding",
            CostPurpose::HighlightRanking => "highlight_ranking",
            CostPurpose::NarratedPart => "narrated_part",
            CostPurpose::CaptionTranslation => "caption_translation",
            CostPurpose::Dubbing => "dubbing",
            CostPurpose::StyleWriting => "style_writing",
            CostPurpose::Help => "help",
            CostPurpose::DossierResearch => "dossier_research",
            CostPurpose::DossierWriting => "dossier_writing",
            CostPurpose::StoryBible => "story_bible",
            CostPurpose::DossierCheck => "dossier_check",
            CostPurpose::ScriptReview => "script_review",
            CostPurpose::PictureReview => "picture_review",
            CostPurpose::ScenePlanReview => "scene_plan_review",
            CostPurpose::ClipReview => "clip_review",
            CostPurpose::DossierReview => "dossier_review",
            CostPurpose::NarrationReview => "narration_review",
            CostPurpose::PostTextsReview => "post_texts_review",
            CostPurpose::MediaReview => "media_review",
        }
    }
}

impl fmt::Display for CostPurpose {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl FromStr for CostPurpose {
    type Err = UnknownCostPurpose;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        CostPurpose::ALL
            .into_iter()
            .find(|purpose| purpose.code() == s)
            .ok_or_else(|| UnknownCostPurpose(s.to_owned()))
    }
}

/// One paid provider call. Never changes once saved, and outlives the
/// channel or video it was for: the money was spent. The one record that
/// goes is of a request written down when its provider accepted it and
/// which that provider then failed without billing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostRecord {
    pub id: CostRecordId,
    pub owner: ProfileId,
    pub provider: Provider,
    /// The model that answered, as the provider named it.
    pub model: String,
    pub purpose: CostPurpose,
    pub usage: Metered,
    pub cost: Cost,
    pub channel: Option<ChannelId>,
    pub project: Option<VideoProjectId>,
    /// The job that made the call.
    pub job: Option<JobId>,
    pub at: SystemTime,
    /// The project, channel and video it was for, with their names when it
    /// was recorded: the store fills it in from `project` or `channel`.
    pub origin: WorkOrigin,
    /// Whose key paid: the app's, or a project's own (#343).
    pub paid_by: KeyPayer,
}

impl CostRecord {
    /// A call that had no rate, priced with `rates` once one covers it;
    /// a priced call keeps its cost.
    pub fn priced_with(mut self, rates: &RateTable) -> CostRecord {
        if self.cost == Cost::Unpriced {
            self.cost = Cost::of(None, rates, self.provider, &self.model, &self.usage);
        }
        self
    }
}

/// What one job's records add up to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct JobCost {
    /// Those with a price.
    pub amount: Money,
    /// Whether a call of it had no rate, so `amount` is not all of it.
    pub unpriced: bool,
}

/// Records added up.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Spend {
    pub total: Money,
    pub providers: BTreeMap<Provider, Money>,
    /// Per channel, most spent first; `None` collects records without one.
    pub channels: Vec<(Option<ChannelId>, Money)>,
    /// Per video project, most spent first.
    pub projects: Vec<(VideoProjectId, Money)>,
    /// Per project the records were for, with the name it had on the
    /// latest of them, most spent first; `None` collects records for no
    /// project.
    pub owners: Vec<(Option<ProjectId>, Option<String>, Money)>,
    /// The provider models that ran without a rate, each once.
    pub unpriced: Vec<(Provider, String)>,
    /// Per provider, what the app's key paid: what the app's budgets count.
    pub app_keys: BTreeMap<Provider, Money>,
    /// Per project and provider, what the project's own key paid: what the
    /// project's budgets count. By project, then provider.
    pub project_keys: Vec<(ProjectId, Provider, Money)>,
}

impl Spend {
    pub fn of<'a>(records: impl IntoIterator<Item = &'a CostRecord>) -> Self {
        let mut spend = Spend::default();
        let mut channels: BTreeMap<Option<String>, (Option<ChannelId>, Money)> = BTreeMap::new();
        let mut projects: BTreeMap<String, (VideoProjectId, Money)> = BTreeMap::new();
        let mut owners: BTreeMap<Option<String>, (Option<ProjectId>, Option<String>, Money)> =
            BTreeMap::new();
        let mut project_keys: BTreeMap<(ProjectId, Provider), Money> = BTreeMap::new();
        for record in records {
            let amount = record.cost.amount();
            spend.total = spend.total.saturating_add(amount);
            let provider = spend.providers.entry(record.provider).or_default();
            *provider = provider.saturating_add(amount);
            let channel = channels
                .entry(record.channel.map(|id| id.to_string()))
                .or_insert((record.channel, Money::ZERO));
            channel.1 = channel.1.saturating_add(amount);
            let owner = owners
                .entry(record.origin.project.map(|id| id.to_string()))
                .or_insert((record.origin.project, None, Money::ZERO));
            owner.2 = owner.2.saturating_add(amount);
            if record.origin.project_name.is_some() {
                owner.1.clone_from(&record.origin.project_name);
            }
            if let Some(project) = record.project {
                let entry = projects
                    .entry(project.to_string())
                    .or_insert((project, Money::ZERO));
                entry.1 = entry.1.saturating_add(amount);
            }
            match record.paid_by {
                KeyPayer::App => {
                    let paid = spend.app_keys.entry(record.provider).or_default();
                    *paid = paid.saturating_add(amount);
                }
                KeyPayer::Project(project) => {
                    let paid = project_keys
                        .entry((project, record.provider))
                        .or_insert(Money::ZERO);
                    *paid = paid.saturating_add(amount);
                }
            }
            if record.cost == Cost::Unpriced
                && !spend
                    .unpriced
                    .iter()
                    .any(|(provider, model)| *provider == record.provider && *model == record.model)
            {
                spend.unpriced.push((record.provider, record.model.clone()));
            }
        }
        spend.channels = channels.into_values().collect();
        spend.channels.sort_by_key(|row| std::cmp::Reverse(row.1));
        spend.projects = projects.into_values().collect();
        spend.projects.sort_by_key(|row| std::cmp::Reverse(row.1));
        spend.owners = owners.into_values().collect();
        spend.owners.sort_by_key(|row| std::cmp::Reverse(row.2));
        spend.project_keys = project_keys
            .into_iter()
            .map(|((project, provider), amount)| (project, provider, amount))
            .collect();
        spend
    }

    pub fn provider(&self, provider: Provider) -> Money {
        self.providers.get(&provider).copied().unwrap_or_default()
    }

    /// What `payer`'s key paid `provider`: what its budget counts.
    pub fn paid_by(&self, payer: KeyPayer, provider: Provider) -> Money {
        match payer {
            KeyPayer::App => self.app_keys.get(&provider).copied().unwrap_or_default(),
            KeyPayer::Project(project) => self
                .project_keys
                .iter()
                .find(|(p, kind, _)| *p == project && *kind == provider)
                .map(|(_, _, amount)| *amount)
                .unwrap_or_default(),
        }
    }
}

/// Persistence port for cost records, the user's rate changes and
/// budgets. Shared with job worker threads.
pub trait CostRepository: Send + Sync {
    /// Saves the record. A record with an id already saved changes
    /// nothing, so a caller that keeps the id can record again after a
    /// crash without counting the call twice.
    fn record_cost(&self, record: &CostRecord) -> Result<(), RepositoryError>;

    /// Takes back the record of a request its provider accepted and then
    /// failed without billing. Nothing happens when it is not there.
    fn remove_cost(&self, id: CostRecordId) -> Result<(), RepositoryError>;

    /// Puts the record right with what the provider says it billed: its
    /// usage in seconds of video and its cost. Its time and payer stay as
    /// they are. Nothing happens when it is not there.
    fn settle_cost(
        &self,
        id: CostRecordId,
        video_seconds: u64,
        cost: Cost,
    ) -> Result<(), RepositoryError>;

    /// Counts the record on `project` from now on: a call paid before its
    /// project existed (recorded on its channel alone when its answer
    /// arrived). Its time and amount stay as they are. Nothing happens
    /// when it is not there.
    fn move_cost(&self, id: CostRecordId, project: VideoProjectId) -> Result<(), RepositoryError>;

    /// The profile's records from `from` (inclusive) to `to` (exclusive),
    /// oldest first.
    fn costs_between(
        &self,
        owner: ProfileId,
        from: SystemTime,
        to: SystemTime,
    ) -> Result<Vec<CostRecord>, RepositoryError>;

    /// A mark that stays the same while nothing saved changes, whoever
    /// writes, so what was added up from the records can be used again.
    /// `None` when it cannot be told: then it is added up each time.
    fn unchanged_since(&self) -> Option<(i64, u64)>;

    /// Every record of a video project, oldest first.
    fn project_costs(&self, project: VideoProjectId) -> Result<Vec<CostRecord>, RepositoryError>;

    /// What each of the profile's jobs that paid for something cost.
    fn job_costs(&self, owner: ProfileId) -> Result<HashMap<JobId, JobCost>, RepositoryError>;

    /// The profile's latest `limit` records for `purpose`, newest first.
    fn recent_costs(
        &self,
        owner: ProfileId,
        purpose: CostPurpose,
        limit: usize,
    ) -> Result<Vec<CostRecord>, RepositoryError>;

    /// The user's changes to the built-in rates.
    fn rate_changes(&self, owner: ProfileId) -> Result<Vec<Rate>, RepositoryError>;

    /// Saves a change, replacing one for the same provider, model and
    /// meter.
    fn save_rate(&self, owner: ProfileId, rate: &Rate) -> Result<(), RepositoryError>;

    fn remove_rate(
        &self,
        owner: ProfileId,
        provider: Provider,
        model: &str,
        meter: Meter,
    ) -> Result<(), RepositoryError>;

    fn budgets(&self, owner: ProfileId) -> Result<Vec<crate::Budget>, RepositoryError>;

    /// Sets the provider's budget, replacing the one it had.
    fn save_budget(&self, owner: ProfileId, budget: &crate::Budget) -> Result<(), RepositoryError>;

    fn remove_budget(&self, owner: ProfileId, provider: Provider) -> Result<(), RepositoryError>;

    /// Every project's budgets for spending with its own keys (#343).
    fn project_budgets(&self, owner: ProfileId) -> Result<Vec<ProjectBudget>, RepositoryError>;

    /// Sets a project's budget for a provider, replacing the one it had.
    fn save_project_budget(&self, budget: &ProjectBudget) -> Result<(), RepositoryError>;

    fn remove_project_budget(
        &self,
        project: ProjectId,
        provider: Provider,
    ) -> Result<(), RepositoryError>;
}

impl<T: CostRepository + ?Sized> CostRepository for Arc<T> {
    fn job_costs(&self, owner: ProfileId) -> Result<HashMap<JobId, JobCost>, RepositoryError> {
        (**self).job_costs(owner)
    }

    fn unchanged_since(&self) -> Option<(i64, u64)> {
        (**self).unchanged_since()
    }

    fn record_cost(&self, record: &CostRecord) -> Result<(), RepositoryError> {
        (**self).record_cost(record)
    }

    fn remove_cost(&self, id: CostRecordId) -> Result<(), RepositoryError> {
        (**self).remove_cost(id)
    }

    fn settle_cost(
        &self,
        id: CostRecordId,
        video_seconds: u64,
        cost: Cost,
    ) -> Result<(), RepositoryError> {
        (**self).settle_cost(id, video_seconds, cost)
    }

    fn move_cost(&self, id: CostRecordId, project: VideoProjectId) -> Result<(), RepositoryError> {
        (**self).move_cost(id, project)
    }

    fn costs_between(
        &self,
        owner: ProfileId,
        from: SystemTime,
        to: SystemTime,
    ) -> Result<Vec<CostRecord>, RepositoryError> {
        (**self).costs_between(owner, from, to)
    }

    fn project_costs(&self, project: VideoProjectId) -> Result<Vec<CostRecord>, RepositoryError> {
        (**self).project_costs(project)
    }

    fn recent_costs(
        &self,
        owner: ProfileId,
        purpose: CostPurpose,
        limit: usize,
    ) -> Result<Vec<CostRecord>, RepositoryError> {
        (**self).recent_costs(owner, purpose, limit)
    }

    fn rate_changes(&self, owner: ProfileId) -> Result<Vec<Rate>, RepositoryError> {
        (**self).rate_changes(owner)
    }

    fn save_rate(&self, owner: ProfileId, rate: &Rate) -> Result<(), RepositoryError> {
        (**self).save_rate(owner, rate)
    }

    fn remove_rate(
        &self,
        owner: ProfileId,
        provider: Provider,
        model: &str,
        meter: Meter,
    ) -> Result<(), RepositoryError> {
        (**self).remove_rate(owner, provider, model, meter)
    }

    fn budgets(&self, owner: ProfileId) -> Result<Vec<crate::Budget>, RepositoryError> {
        (**self).budgets(owner)
    }

    fn save_budget(&self, owner: ProfileId, budget: &crate::Budget) -> Result<(), RepositoryError> {
        (**self).save_budget(owner, budget)
    }

    fn remove_budget(&self, owner: ProfileId, provider: Provider) -> Result<(), RepositoryError> {
        (**self).remove_budget(owner, provider)
    }

    fn project_budgets(&self, owner: ProfileId) -> Result<Vec<ProjectBudget>, RepositoryError> {
        (**self).project_budgets(owner)
    }

    fn save_project_budget(&self, budget: &ProjectBudget) -> Result<(), RepositoryError> {
        (**self).save_project_budget(budget)
    }

    fn remove_project_budget(
        &self,
        project: ProjectId,
        provider: Provider,
    ) -> Result<(), RepositoryError> {
        (**self).remove_project_budget(project, provider)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dollars(text: &str) -> Money {
        Money::parse(text).unwrap()
    }

    fn rate(provider: Provider, model: &str, meter: Meter, price: &str) -> Rate {
        Rate::new(provider, model, meter, price).unwrap()
    }

    #[test]
    fn amounts_parse_as_typed() {
        assert_eq!(dollars("12"), Money::from_micros(12_000_000));
        assert_eq!(dollars("0.5"), Money::from_micros(500_000));
        assert_eq!(dollars("3,75"), Money::from_cents(375));
        assert_eq!(dollars(" $4.20 "), Money::from_cents(420));
        assert_eq!(dollars("US$ 4,20"), Money::from_cents(420));
        assert_eq!(dollars(".25"), Money::from_cents(25));
        assert_eq!(dollars("7."), Money::from_cents(700));
        assert_eq!(dollars("0.042"), Money::from_micros(42_000));
        assert_eq!(dollars("0.000001"), Money::from_micros(1));
        assert_eq!(dollars("0"), Money::ZERO);
        assert_eq!(dollars("US$\u{a0}4,20"), Money::from_cents(420));
    }

    #[test]
    fn a_comma_and_a_point_read_as_the_same_amount() {
        for (point, micros) in [
            ("5.00", 5_000_000),
            ("0.5", 500_000),
            (".25", 250_000),
            ("7.", 7_000_000),
            ("0.125", 125_000),
            ("3.1250", 3_125_000),
            ("1000.00", 1_000_000_000),
            ("1234.567", 1_234_567_000),
            ("0.000001", 1),
        ] {
            assert_eq!(dollars(point), Money::from_micros(micros), "{point}");
            let comma = point.replace('.', ",");
            assert_eq!(dollars(&comma), Money::from_micros(micros), "{comma}");
        }
    }

    #[test]
    fn an_amount_that_could_be_thousands_is_refused_not_guessed() {
        for text in ["1.000", "1,000", "12.500", "999,999", "$1,000", "US$ 1.000"] {
            assert_eq!(Money::parse(text), Err(MoneyError::Ambiguous), "{text}");
        }
        // Both separators, or one twice, are thousands however they are read.
        for text in ["1.234,56", "1,234.56", "1.000.000", "1,000,000", "5,0.0"] {
            assert_eq!(Money::parse(text), Err(MoneyError::Invalid), "{text}");
        }
    }

    #[test]
    fn a_provider_s_decimal_is_never_taken_for_thousands() {
        for (text, micros) in [
            ("5.040", 5_040_000),
            ("1.000", 1_000_000),
            ("0.336", 336_000),
        ] {
            assert_eq!(Money::from_decimal(text), Ok(Money::from_micros(micros)));
        }
        assert_eq!(Money::from_decimal("5,040"), Err(MoneyError::Invalid));
        assert_eq!(
            Money::from_decimal("5.0400001"),
            Err(MoneyError::TooPrecise)
        );
    }

    #[test]
    fn every_amount_printed_reads_back_with_either_separator() {
        let wholes = [0, 1, 9, 10, 99, 100, 999, 1_000, 1_234, 999_999];
        let fractions = [
            0, 1, 10, 999, 1_000, 1_001, 5_000, 10_000, 100_000, 125_000, 120_500, 999_000, 999_999,
        ];
        for whole in wholes {
            for fraction in fractions {
                let money = Money::from_micros(whole * Money::MICROS_PER_DOLLAR + fraction);
                let text = money.to_string();
                assert_eq!(Money::parse(&text), Ok(money), "{text}");
                let comma = text.replace('.', ",");
                assert_eq!(Money::parse(&comma), Ok(money), "{comma}");
            }
        }
        assert_eq!(Money::parse(&Money::MAX.to_string()), Ok(Money::MAX));
    }

    #[test]
    fn amounts_print_as_they_are_typed() {
        for (amount, text) in [
            ("12.5", "12.50"),
            ("0.042", "0.042"),
            ("0", "0.00"),
            ("7", "7.00"),
            ("3.1250", "3.1250"),
            ("999.0010", "999.0010"),
            ("0.125", "0.125"),
            ("1234.567", "1234.567"),
            ("1000", "1000.00"),
        ] {
            let money = dollars(amount);
            assert_eq!(money.to_string(), text);
            assert_eq!(Money::parse(&money.to_string()), Ok(money));
        }
    }

    #[test]
    fn amounts_that_cannot_be_read_say_why() {
        assert_eq!(Money::parse("  "), Err(MoneyError::Required));
        assert_eq!(Money::parse("$"), Err(MoneyError::Required));
        for invalid in ["abc", "-1", "1.2.3", "1,000.00", "1 000", ".", "1e3", "+2"] {
            assert_eq!(Money::parse(invalid), Err(MoneyError::Invalid), "{invalid}");
        }
        assert_eq!(Money::parse("0.0000001"), Err(MoneyError::TooPrecise));
        assert_eq!(Money::parse("1000000001"), Err(MoneyError::TooLarge));
        assert_eq!(
            Money::parse("99999999999999999999999"),
            Err(MoneyError::TooLarge)
        );
        assert_eq!(dollars("1000000000"), Money::MAX);
    }

    #[test]
    fn money_splits_into_dollars_and_millionths() {
        assert_eq!(dollars("12.345678").split(), (12, 345_678));
        let sum: Money = [dollars("1.5"), dollars("2.25")].into_iter().sum();
        assert_eq!(sum, dollars("3.75"));
        assert_eq!(dollars("1").saturating_sub(dollars("2")), Money::ZERO);
        assert_eq!(dollars("0.05").times(3), dollars("0.15"));
    }

    #[test]
    fn meters_round_trip_through_their_codes() {
        for meter in Meter::ALL {
            assert_eq!(meter.code().parse::<Meter>(), Ok(meter));
        }
        assert!("credits".parse::<Meter>().is_err());
        for purpose in CostPurpose::ALL {
            assert_eq!(purpose.code().parse::<CostPurpose>(), Ok(purpose));
        }
    }

    #[test]
    fn a_rate_charges_per_million_tokens_or_thousand_characters() {
        let input = rate(Provider::Claude, "claude-opus-5-5", Meter::InputTokens, "4");
        assert_eq!(input.charge(1_000_000), dollars("4"));
        assert_eq!(input.charge(812), Money::from_micros(3_248));
        let speech = rate(
            Provider::ElevenLabs,
            "eleven_multilingual_v2",
            Meter::Characters,
            "0.10",
        );
        assert_eq!(speech.charge(1_500), dollars("0.15"));
        // Rounded to the nearest millionth.
        let jev = rate(Provider::TypeSafe, "jev", Meter::InputTokens, "0.042");
        assert_eq!(jev.charge(300), Money::from_micros(13));
        assert_eq!(jev.charge(0), Money::ZERO);
    }

    #[test]
    fn rates_are_checked_as_typed() {
        assert_eq!(
            Rate::new(Provider::YouTubeData, "", Meter::InputTokens, "1"),
            Err(RateFieldError::NotPaid)
        );
        assert_eq!(
            Rate::new(Provider::Claude, "claude opus", Meter::InputTokens, "1"),
            Err(RateFieldError::ModelHasSpaces)
        );
        assert_eq!(
            Rate::new(Provider::Claude, &"m".repeat(101), Meter::InputTokens, "1"),
            Err(RateFieldError::ModelTooLong)
        );
        assert_eq!(
            Rate::new(Provider::Claude, "m", Meter::InputTokens, "x"),
            Err(RateFieldError::Price(MoneyError::Invalid))
        );
        let trimmed = rate(Provider::Claude, "  claude-x  ", Meter::InputTokens, "1");
        assert_eq!(trimmed.model, "claude-x");
    }

    fn table() -> RateTable {
        RateTable::new(vec![
            rate(Provider::Claude, "", Meter::InputTokens, "10"),
            rate(Provider::Claude, "claude-opus-5-5", Meter::InputTokens, "4"),
            rate(
                Provider::Claude,
                "claude-opus-5-5",
                Meter::OutputTokens,
                "20",
            ),
            rate(
                Provider::Gemini,
                "gemini-3.1-flash-image",
                Meter::InputTokens,
                "0.5",
            ),
            rate(
                Provider::Gemini,
                "gemini-3.1-flash-image",
                Meter::OutputTokens,
                "3",
            ),
            rate(
                Provider::Gemini,
                "gemini-3.1-flash-image",
                Meter::ImageTokens,
                "60",
            ),
        ])
    }

    #[test]
    fn the_most_specific_model_rate_wins() {
        let table = table();
        let opus = table
            .rate(Provider::Claude, "claude-opus-5-5", Meter::InputTokens)
            .unwrap();
        assert_eq!(opus.price, dollars("4"));
        // A dated or later version of a model matches its prefix.
        let dated = table
            .rate(
                Provider::Claude,
                "claude-opus-5-5-20261001",
                Meter::InputTokens,
            )
            .unwrap();
        assert_eq!(dated.price, dollars("4"));
        let other = table
            .rate(Provider::Claude, "claude-haiku-4-5", Meter::InputTokens)
            .unwrap();
        assert_eq!(other.price, dollars("10"), "the provider-wide rate");
        assert!(
            table
                .rate(Provider::Claude, "claude-haiku-4-5", Meter::OutputTokens)
                .is_none()
        );
        assert!(
            table
                .rate(Provider::ElevenLabs, "x", Meter::Characters)
                .is_none()
        );
    }

    #[test]
    fn a_price_adds_every_used_meter() {
        let table = table();
        let usage = Metered {
            input_tokens: 812,
            output_tokens: 2_431,
            ..Metered::default()
        };
        // 812 × $4/M + 2,431 × $20/M.
        assert_eq!(
            table.price(Provider::Claude, "claude-opus-5-5", &usage),
            Some(Money::from_micros(3_248 + 48_620))
        );
        let image = Metered {
            input_tokens: 14,
            output_tokens: 218,
            image_tokens: 1_680,
            ..Metered::default()
        };
        assert_eq!(
            table.price(Provider::Gemini, "gemini-3.1-flash-image", &image),
            Some(Money::from_micros(7 + 654 + 100_800))
        );
        // An unused meter needs no rate; a used one without a rate leaves
        // the call unpriced.
        let input_only = Metered {
            input_tokens: 10,
            ..Metered::default()
        };
        assert!(
            table
                .price(Provider::Claude, "claude-haiku-4-5", &input_only)
                .is_some()
        );
        assert_eq!(
            table.price(Provider::Claude, "claude-haiku-4-5", &usage),
            None
        );
        assert_eq!(
            table.price(Provider::Claude, "any", &Metered::default()),
            Some(Money::ZERO)
        );
    }

    #[test]
    fn video_is_priced_per_second_of_the_model() {
        let table = RateTable::new(vec![
            rate(
                Provider::Higgsfield,
                "kling-video/",
                Meter::VideoSeconds,
                "0.07",
            ),
            rate(
                Provider::Higgsfield,
                "kling-video/v3.0/",
                Meter::VideoSeconds,
                "0.112",
            ),
        ]);
        let eight = Metered::video_seconds(8);
        assert_eq!(
            table.price(
                Provider::Higgsfield,
                "kling-video/v3.0/std/image-to-video",
                &eight
            ),
            Some(dollars("0.896"))
        );
        assert_eq!(
            table.price(
                Provider::Higgsfield,
                "kling-video/v2.6/pro/image-to-video",
                &eight
            ),
            Some(dollars("0.56")),
            "the most specific rate wins"
        );
        assert_eq!(Meter::VideoSeconds.code().parse(), Ok(Meter::VideoSeconds));
        assert_eq!("scene_clip".parse(), Ok(CostPurpose::SceneClip));
        assert_eq!("clip_edit".parse(), Ok(CostPurpose::ClipEdit));
    }

    #[test]
    fn audio_is_priced_per_hour() {
        let table = RateTable::new(vec![rate(
            Provider::ElevenLabs,
            "forced_alignment",
            Meter::AudioSeconds,
            "0.22",
        )]);
        assert_eq!(
            table.price(
                Provider::ElevenLabs,
                "forced_alignment",
                &Metered::audio_seconds(1_800)
            ),
            Some(dollars("0.11"))
        );
        assert_eq!(
            table.price(
                Provider::ElevenLabs,
                "eleven_multilingual_v2",
                &Metered::audio_seconds(60)
            ),
            None,
            "speech models are not aligners"
        );
        assert_eq!(Meter::AudioSeconds.code().parse(), Ok(Meter::AudioSeconds));
        assert_eq!(
            "narration_alignment".parse(),
            Ok(CostPurpose::NarrationAlignment)
        );
    }

    #[test]
    fn x_posts_are_priced_one_by_one_and_a_link_costs_more() {
        let table = RateTable::new(vec![
            rate(Provider::X, "post", Meter::Posts, "0.015"),
            rate(Provider::X, "post-with-link", Meter::Posts, "0.20"),
        ]);
        assert_eq!(
            table.price(Provider::X, "post", &Metered::posts(1)),
            Some(dollars("0.015"))
        );
        assert_eq!(
            table.price(Provider::X, "post-with-link", &Metered::posts(2)),
            Some(dollars("0.40")),
            "the most specific rate wins"
        );
        assert_eq!(Meter::Posts.code().parse(), Ok(Meter::Posts));
        assert_eq!("post".parse(), Ok(CostPurpose::Post));
    }

    #[test]
    fn a_post_with_a_link_is_priced_as_one() {
        for text in [
            "Plutão, explicado. https://bardo.app/v/1",
            "Mais em www.exemplo.com.br",
            "Mais em exemplo.com.br!",
            "(veja bardo.app)",
        ] {
            assert_eq!(x_post_model(text), X_POST_WITH_LINK, "{text}");
        }
        for text in [
            "Por que Plutão deixou de ser planeta? #espaço",
            "Pi é 3.14, e.g. um número.",
            "Fim... ou não?",
            "fale@exemplo.com",
        ] {
            assert_eq!(x_post_model(text), X_POST, "{text}");
        }
    }

    #[test]
    fn changes_replace_or_add_to_the_defaults() {
        let defaults = vec![
            rate(Provider::Claude, "claude-opus-5-5", Meter::InputTokens, "4"),
            rate(
                Provider::Claude,
                "claude-opus-5-5",
                Meter::OutputTokens,
                "20",
            ),
        ];
        let changes = vec![
            rate(
                Provider::Claude,
                "claude-opus-5-5",
                Meter::InputTokens,
                "3.5",
            ),
            rate(
                Provider::Claude,
                "claude-sonnet-5-5",
                Meter::InputTokens,
                "2",
            ),
        ];
        let table = RateTable::with_changes(&defaults, &changes);
        assert_eq!(table.rates().len(), 3);
        let price = |model: &str, meter: Meter| {
            table
                .rate(Provider::Claude, model, meter)
                .map(|rate| rate.price)
        };
        assert_eq!(
            price("claude-opus-5-5", Meter::InputTokens),
            Some(dollars("3.5"))
        );
        assert_eq!(
            price("claude-opus-5-5", Meter::OutputTokens),
            Some(dollars("20"))
        );
        assert_eq!(
            price("claude-sonnet-5-5", Meter::InputTokens),
            Some(dollars("2"))
        );
    }

    #[test]
    fn a_cost_is_reported_estimated_or_unpriced() {
        let table = table();
        let usage = Metered::from(TokenUsage {
            input_tokens: 1_000_000,
            output_tokens: 0,
            cached_input_tokens: 0,
        });
        assert_eq!(
            Cost::of(
                Some(dollars("1")),
                &table,
                Provider::Claude,
                "claude-opus-5-5",
                &usage
            ),
            Cost::Reported(dollars("1"))
        );
        assert_eq!(
            Cost::of(None, &table, Provider::Claude, "claude-opus-5-5", &usage),
            Cost::Estimated(dollars("4"))
        );
        let cost = Cost::of(
            None,
            &table,
            Provider::ElevenLabs,
            "v2",
            &Metered::characters(5),
        );
        assert_eq!(cost, Cost::Unpriced);
        assert_eq!(cost.amount(), Money::ZERO);
    }

    #[test]
    fn tokens_read_from_the_cache_are_priced_as_cache_reads() {
        // OpenAI counts the tokens it read from its prompt cache inside
        // the tokens sent (#565): they are priced at their own rate, the
        // rest of what was sent as plain input, reasoning as output.
        let table = RateTable::new(vec![
            rate(Provider::Claude, "gpt-6.2-sol", Meter::InputTokens, "2"),
            rate(
                Provider::Claude,
                "gpt-6.2-sol",
                Meter::CacheReadTokens,
                "0.10",
            ),
            rate(Provider::Claude, "gpt-6.2-sol", Meter::OutputTokens, "10"),
        ]);
        let usage = TokenUsage {
            input_tokens: 1_500_000,
            cached_input_tokens: 1_000_000,
            output_tokens: 100_000,
        };
        let metered = Metered::from(usage);
        assert_eq!(metered.input_tokens, 500_000);
        assert_eq!(metered.cache_read_tokens, 1_000_000);
        assert_eq!(
            Cost::of(
                None,
                &table,
                Provider::Claude,
                "gpt-6.2-sol-2026-11-20",
                &metered
            ),
            Cost::Estimated(dollars("2.1")),
            "1.00 sent, 0.10 from the cache, 1.00 written"
        );
        // Provenance records every token sent, and which came from the
        // cache.
        assert_eq!(metered.tokens(), usage);
    }

    #[test]
    fn a_cache_count_larger_than_what_was_sent_is_not_priced_twice() {
        let metered = Metered::from(TokenUsage {
            input_tokens: 10,
            cached_input_tokens: 25,
            output_tokens: 0,
        });
        assert_eq!(metered.input_tokens, 0);
        assert_eq!(metered.cache_read_tokens, 10);
    }

    #[test]
    fn usage_averages_and_multiplies() {
        let samples = [
            Metered {
                input_tokens: 100,
                output_tokens: 1_000,
                ..Metered::default()
            },
            Metered {
                input_tokens: 201,
                output_tokens: 3_000,
                ..Metered::default()
            },
        ];
        let mean = Metered::mean(&samples).unwrap();
        assert_eq!(mean.input_tokens, 151, "rounded up");
        assert_eq!(mean.output_tokens, 2_000);
        assert_eq!(Metered::mean(&[]), None);
        assert_eq!(mean.times(3).output_tokens, 6_000);
        let image = Metered {
            input_tokens: 14,
            output_tokens: 218,
            image_tokens: 1_680,
            ..Metered::default()
        };
        assert_eq!(
            image.tokens(),
            TokenUsage {
                input_tokens: 14,
                output_tokens: 1_898,
                cached_input_tokens: 0,
            }
        );
    }

    fn record(
        provider: Provider,
        model: &str,
        cost: Cost,
        channel: Option<ChannelId>,
        project: Option<VideoProjectId>,
    ) -> CostRecord {
        CostRecord {
            id: CostRecordId::new(),
            owner: ProfileId::new(),
            provider,
            model: model.into(),
            purpose: CostPurpose::Script,
            usage: Metered::default(),
            cost,
            channel,
            project,
            job: None,
            at: SystemTime::UNIX_EPOCH,
            origin: WorkOrigin::default(),
            paid_by: KeyPayer::App,
        }
    }

    #[test]
    fn an_unpriced_call_is_priced_once_a_rate_covers_it() {
        let rates = RateTable::new(vec![rate(
            Provider::Claude,
            "claude",
            Meter::OutputTokens,
            "10",
        )]);
        let mut unpriced = record(Provider::Claude, "claude-x", Cost::Unpriced, None, None);
        unpriced.usage.output_tokens = 100_000;
        assert_eq!(
            unpriced.clone().priced_with(&rates).cost,
            Cost::Estimated(dollars("1"))
        );
        let mut elsewhere = unpriced.clone();
        elsewhere.model = "other".into();
        assert_eq!(elsewhere.priced_with(&rates).cost, Cost::Unpriced);
        let mut kept = unpriced;
        kept.cost = Cost::Estimated(dollars("3"));
        assert_eq!(kept.priced_with(&rates).cost, Cost::Estimated(dollars("3")));
    }

    #[test]
    fn spend_adds_up_per_provider_channel_and_project() {
        let (space, cooking) = (ChannelId::new(), ChannelId::new());
        let (probe, launch) = (VideoProjectId::new(), VideoProjectId::new());
        let records = [
            record(
                Provider::Claude,
                "opus",
                Cost::Estimated(dollars("0.05")),
                Some(space),
                Some(probe),
            ),
            record(
                Provider::ElevenLabs,
                "v2",
                Cost::Estimated(dollars("0.30")),
                Some(space),
                Some(probe),
            ),
            record(
                Provider::Claude,
                "opus",
                Cost::Reported(dollars("0.10")),
                Some(space),
                Some(launch),
            ),
            record(
                Provider::Claude,
                "opus",
                Cost::Estimated(dollars("0.02")),
                Some(cooking),
                None,
            ),
            record(Provider::Gemini, "img", Cost::Unpriced, None, None),
            record(Provider::Gemini, "img", Cost::Unpriced, None, None),
        ];
        let spend = Spend::of(&records);
        assert_eq!(spend.total, dollars("0.47"));
        assert_eq!(spend.provider(Provider::Claude), dollars("0.17"));
        assert_eq!(spend.provider(Provider::ElevenLabs), dollars("0.30"));
        assert_eq!(spend.provider(Provider::Gemini), Money::ZERO);
        assert_eq!(spend.provider(Provider::TypeSafe), Money::ZERO);
        assert_eq!(
            spend.channels,
            [
                (Some(space), dollars("0.45")),
                (Some(cooking), dollars("0.02")),
                (None, Money::ZERO)
            ]
        );
        assert_eq!(
            spend.projects,
            [(probe, dollars("0.35")), (launch, dollars("0.10"))]
        );
        assert_eq!(spend.unpriced, [(Provider::Gemini, "img".to_owned())]);
        assert_eq!(Spend::of(&[]), Spend::default());
    }

    #[test]
    fn spend_adds_up_per_project_with_its_latest_name() {
        let brand = ProjectId::new();
        let mut first = record(
            Provider::Claude,
            "opus",
            Cost::Reported(dollars("0.10")),
            None,
            None,
        );
        first.origin.project = Some(brand);
        first.origin.project_name = Some("Old name".into());
        let mut second = first.clone();
        second.id = CostRecordId::new();
        second.cost = Cost::Reported(dollars("0.30"));
        second.origin.project_name = Some("New name".into());
        let loose = record(
            Provider::Claude,
            "opus",
            Cost::Reported(dollars("0.05")),
            None,
            None,
        );

        let spend = Spend::of(&[first, second, loose]);
        assert_eq!(
            spend.owners,
            [
                (Some(brand), Some("New name".to_owned()), dollars("0.40")),
                (None, None, dollars("0.05")),
            ]
        );
    }

    #[test]
    fn spend_tells_the_apps_key_from_each_projects_own() {
        let (brand, other) = (ProjectId::new(), ProjectId::new());
        let paid = |amount: &str, provider: Provider, payer: KeyPayer| {
            let mut record = record(provider, "m", Cost::Reported(dollars(amount)), None, None);
            record.paid_by = payer;
            // Work for a project may still pay with the app's key.
            record.origin.project = Some(brand);
            record
        };
        let spend = Spend::of(&[
            paid("1", Provider::Claude, KeyPayer::App),
            paid("2", Provider::Claude, KeyPayer::Project(brand)),
            paid("4", Provider::Claude, KeyPayer::Project(brand)),
            paid("8", Provider::Gemini, KeyPayer::Project(other)),
        ]);
        assert_eq!(spend.provider(Provider::Claude), dollars("7"));
        assert_eq!(spend.paid_by(KeyPayer::App, Provider::Claude), dollars("1"));
        assert_eq!(
            spend.paid_by(KeyPayer::Project(brand), Provider::Claude),
            dollars("6")
        );
        assert_eq!(
            spend.paid_by(KeyPayer::Project(other), Provider::Gemini),
            dollars("8")
        );
        assert_eq!(spend.paid_by(KeyPayer::App, Provider::Gemini), Money::ZERO);
        assert_eq!(
            spend.paid_by(KeyPayer::Project(other), Provider::Claude),
            Money::ZERO
        );
    }

    #[test]
    fn tokens_are_summed_without_passing_the_largest_count() {
        let used = Metered {
            input_tokens: u64::MAX - 5,
            cache_write_tokens: 10,
            cache_read_tokens: 10,
            output_tokens: u64::MAX,
            image_tokens: 1,
            ..Metered::default()
        };
        assert_eq!(used.tokens().input_tokens, u64::MAX);
        assert_eq!(used.tokens().output_tokens, u64::MAX);
    }
}
