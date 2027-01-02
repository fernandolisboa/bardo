//! Who does Bardo's text and research (#570, ADR-0061 §1-2).
//!
//! The text provider is one setting for every text task: Claude (by its
//! route, ADR-0060), OpenAI or Google. Features keep asking for "the
//! Claude key" and planning "a Claude call", as they always did: the key
//! ring hands them a stand-in for the chosen provider's key when that
//! provider is not Claude ([`stand_in`]), the cost book prices the call
//! under the chosen provider and model ([`crate::costs::CostBook::routed`]),
//! and the route-aware generator ([`crate::claude_route::RoutedText`])
//! sends the request to the chosen provider with its real key. That
//! generator is the one place that decides who answers; the stand-in
//! never leaves Bardo.
//!
//! The AI checks go to a model of their own when the user picked one, the
//! *checker* (#787, ADR-0061 point 13). A check runs under
//! [`AiChoiceHandle::checking`]: while it is held, the checker is who
//! writes, so the key, the price, the request and its record are the
//! checker's by the same path as any other text, and no check names a
//! provider. A planned call says which of the two it is
//! ([`crate::costs::Role`]).
//!
//! Research on the web is a setting of its own, never changed by the text
//! provider's. Its jobs read the research provider's own key, as it is
//! saved ([`research_key`]).

use std::cell::Cell;
use std::sync::{Arc, RwLock};

use bardo_domain::{
    ApiKey, Checker, ProfileId, Provider, ResearchProvider, SecretStore, SecretStoreError,
    TextGenerator, TextModel, TextModelRef, TextProvider, WebResearcher,
};

/// One generator per main model of a text provider other than Claude.
#[derive(Clone)]
pub struct TextWriter {
    pub provider: TextProvider,
    /// The main model it writes main-model tasks with.
    pub main_model: &'static str,
    pub generator: Arc<dyn TextGenerator>,
}

/// One web researcher per main model of a research provider other than
/// Claude.
#[derive(Clone)]
pub struct TextResearcher {
    pub provider: ResearchProvider,
    pub main_model: &'static str,
    pub researcher: Arc<dyn WebResearcher>,
}

/// The text and research adapters of the providers other than Claude.
#[derive(Clone, Default)]
pub struct OtherProviders {
    pub writers: Vec<TextWriter>,
    pub researchers: Vec<TextResearcher>,
    /// OpenAI's text on the ChatGPT plan (#572): only in a build that
    /// offers the plan's route (`CHATGPT_PLAN_ROUTE_ON`).
    pub chatgpt_plan: Option<Arc<dyn crate::ChatGptPlanWriter>>,
    /// The indexes of primary sources a dossier's research takes leads
    /// from (#672, ADR-0063): Firecrawl's two.
    pub indexes: Vec<Arc<dyn bardo_domain::ReferenceIndex>>,
}

impl OtherProviders {
    /// OpenAI's and Google's adapters over HTTPS, one per main model.
    pub fn live() -> Self {
        let mut writers = Vec::new();
        for model in bardo_ai::openai::MAIN_MODELS {
            writers.push(TextWriter {
                provider: TextProvider::OpenAi,
                main_model: model,
                generator: Arc::new(bardo_ai::OpenAiTextGenerator::new().with_main_model(model)),
            });
        }
        for model in bardo_ai::gemini_text::MAIN_MODELS {
            writers.push(TextWriter {
                provider: TextProvider::Google,
                main_model: model,
                generator: Arc::new(bardo_ai::GeminiTextGenerator::new().with_main_model(model)),
            });
        }
        let researchers = bardo_ai::openai::MAIN_MODELS
            .into_iter()
            .map(|model| TextResearcher {
                provider: ResearchProvider::OpenAi,
                main_model: model,
                researcher: Arc::new(bardo_ai::OpenAiWebResearcher::new().with_model(model)),
            })
            .collect();
        Self {
            writers,
            researchers,
            indexes: vec![Arc::new(bardo_ai::FirecrawlIndexes::new())],
            chatgpt_plan: crate::CHATGPT_PLAN_ROUTE_ON.then(|| {
                Arc::new(bardo_ai::ChatGptPlanText::new()) as Arc<dyn crate::ChatGptPlanWriter>
            }),
        }
    }

    pub(crate) fn writer(
        &self,
        provider: TextProvider,
        main_model: &str,
    ) -> Option<&Arc<dyn TextGenerator>> {
        self.writers
            .iter()
            .find(|writer| writer.provider == provider && writer.main_model == main_model)
            .map(|writer| &writer.generator)
    }

    pub(crate) fn researcher(
        &self,
        provider: ResearchProvider,
        main_model: &str,
    ) -> Option<&Arc<dyn WebResearcher>> {
        self.researchers
            .iter()
            .find(|found| found.provider == provider && found.main_model == main_model)
            .map(|found| &found.researcher)
    }
}

/// The main models of `provider`, its default first.
pub fn main_models(provider: TextProvider) -> &'static [&'static str] {
    match provider {
        TextProvider::Claude => &[bardo_ai::claude::MODEL],
        TextProvider::OpenAi => &bardo_ai::openai::MAIN_MODELS,
        TextProvider::Google => &bardo_ai::gemini_text::MAIN_MODELS,
    }
}

/// The main model a saved choice names for `provider`: an offered model as
/// it is, a retired one as its replacement, and anything else (empty, or
/// another provider's) as the provider's default.
pub fn main_model(provider: TextProvider, saved: &str) -> &'static str {
    let found = match provider {
        TextProvider::Claude => None,
        TextProvider::OpenAi => bardo_ai::openai::main_model(saved),
        TextProvider::Google => bardo_ai::gemini_text::main_model(saved),
    };
    found.unwrap_or(main_models(provider)[0])
}

/// The model a channel's or a video's choice names today: an offered one
/// as it is, a retired one as its replacement, and `None` for one nobody
/// offers, which no other replaces by itself. Claude's is Bardo's own.
pub(crate) fn offered(saved: &TextModelRef) -> Option<TextModelRef> {
    let provider = saved.provider();
    let model = match provider {
        TextProvider::Claude => bardo_ai::claude::MODEL,
        TextProvider::OpenAi => bardo_ai::openai::main_model(saved.model())?,
        TextProvider::Google => bardo_ai::gemini_text::main_model(saved.model())?,
    };
    TextModelRef::new(provider, model).ok()
}

/// `checker` as it is offered today: a retired model as its replacement,
/// and `None` for one nobody offers, which nothing replaces by itself, not
/// even the writer.
pub(crate) fn offered_checker(checker: &Checker) -> Option<Checker> {
    match checker {
        Checker::SameAsWriter => Some(Checker::SameAsWriter),
        Checker::Model(model) => offered(model).map(Checker::Model),
    }
}

/// Claude's main model, as a choice names it.
pub(crate) fn claude() -> TextModelRef {
    TextModelRef::new(TextProvider::Claude, bardo_ai::claude::MODEL).expect("a valid model id")
}

/// The model a request for `model` is sent to on `provider`.
pub fn model_id(provider: TextProvider, saved: &str, model: TextModel) -> &'static str {
    match (provider, model) {
        (TextProvider::Claude, model) => bardo_ai::claude::model_id(model),
        (provider, TextModel::Main) => main_model(provider, saved),
        (TextProvider::OpenAi, TextModel::Quick) => bardo_ai::openai::QUICK_MODEL,
        (TextProvider::Google, TextModel::Quick) => bardo_ai::gemini_text::QUICK_MODEL,
    }
}

/// The model a research by `provider` runs on: OpenAI's main model the
/// user picked in Settings when OpenAI also writes there, else OpenAI's
/// default. A video's own text model does not change it (#607).
pub fn research_model(provider: ResearchProvider, choice: &AiChoice) -> &'static str {
    let (text, text_model) = choice
        .settings_text
        .as_ref()
        .map_or((choice.text, &choice.text_model), |(text, model)| {
            (*text, model)
        });
    match provider {
        ResearchProvider::OpenAi if text == TextProvider::OpenAi => {
            main_model(TextProvider::OpenAi, text_model)
        }
        ResearchProvider::OpenAi => bardo_ai::openai::MODEL,
        ResearchProvider::Claude | ResearchProvider::Google => bardo_ai::claude::MODEL,
    }
}

/// The text and research choices as they stand.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AiChoice {
    pub text: TextProvider,
    /// As saved; read through [`main_model`].
    pub text_model: String,
    pub research: ResearchProvider,
    /// The default picture model, as saved (#573); `None` for the
    /// catalog's default. Read through [`crate::pictures::PictureChoice`].
    pub picture: Option<bardo_domain::ImageModelRef>,
    /// Who writes down a recording's words (#574).
    pub transcription: bardo_domain::TranscriptionProvider,
    /// The model ElevenLabs' voices read narration with (#732).
    pub narration: bardo_domain::NarrationModel,
    /// Who analyses a reference video's file (#588).
    pub video_analysis: bardo_domain::VideoAnalysisProvider,
    /// Whether every video is made with its channel's models, whatever it
    /// picked for itself (#607).
    pub channel_only: bool,
    /// What Settings says of the text while a video's own model stands in
    /// for it (#607); `None` when `text` is Settings'.
    pub settings_text: Option<(TextProvider, String)>,
    /// Who does the AI checks where no video or channel says (#787).
    pub checker: Checker,
    /// Who writes the pages of custom scenes (#741); `None` is the video's
    /// text model.
    pub scene_writing: Option<TextModelRef>,
}

impl AiChoice {
    /// The choices `profile` saved.
    pub fn of(profile: &bardo_domain::UserProfile) -> Self {
        Self {
            text: profile.text_provider,
            text_model: profile.text_model.clone(),
            research: profile.research_provider,
            picture: profile.picture_model.clone(),
            transcription: profile.transcription_provider,
            narration: profile.narration_model,
            video_analysis: profile.video_analysis_provider,
            channel_only: !profile.models_per_video,
            settings_text: None,
            checker: profile.checker.clone(),
            scene_writing: profile.scene_writing.clone(),
        }
    }

    /// The main model text tasks are written with now.
    pub fn main_model(&self) -> &'static str {
        main_model(self.text, &self.text_model)
    }
}

/// The choices, shared by the app, the key ring, the cost book and the
/// generators the jobs use.
#[derive(Clone, Default)]
pub(crate) struct AiChoiceHandle(Arc<RwLock<AiChoice>>);

impl AiChoiceHandle {
    /// The choices as they stand for this thread: the text model is the
    /// one of the video it works for, when it has or follows one of its
    /// own ([`writing_with`]).
    pub(crate) fn now(&self) -> AiChoice {
        let mut choice = self.0.read().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(model) = writing_now() {
            let settings = (
                std::mem::replace(&mut choice.text, model.provider()),
                std::mem::replace(&mut choice.text_model, model.model().to_owned()),
            );
            choice.settings_text = Some(settings);
        }
        choice
    }

    pub(crate) fn channel_only(&self) -> bool {
        self.0
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .channel_only
    }

    pub(crate) fn set(&self, choice: AiChoice) {
        *self.0.write().unwrap_or_else(|e| e.into_inner()) = choice;
    }

    pub(crate) fn text(&self) -> TextProvider {
        writing_now().map_or_else(
            || self.0.read().unwrap_or_else(|e| e.into_inner()).text,
            |model| model.provider(),
        )
    }

    /// Has *Scene writing*'s model stand as who writes until the guard is
    /// dropped (#741), and so as who checks where the writer does. Does
    /// nothing while it is *Same as text*, or while a checker of its own
    /// stands.
    pub(crate) fn writing_scenes(&self) -> Writing {
        let now = WORKING.with(|working| working.borrow().clone());
        let chosen = self
            .0
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .scene_writing
            .clone();
        stand(match chosen {
            Some(model) if !now.checks => Working {
                writes: Some(model),
                ..now
            },
            _ => now,
        })
    }

    /// Has the checker of the video this thread works for stand as who
    /// writes until the guard is dropped (#787). Does nothing while it is
    /// the writer, and nothing more when held twice.
    pub(crate) fn checking(&self) -> Writing {
        let checker = WORKING
            .with(|working| working.borrow().checker.clone())
            .unwrap_or_else(|| {
                self.0
                    .read()
                    .unwrap_or_else(|e| e.into_inner())
                    .checker
                    .clone()
            });
        let now = WORKING.with(|working| working.borrow().clone());
        stand(match checker {
            Checker::SameAsWriter => now,
            Checker::Model(model) => Working {
                writes: Some(model),
                checks: true,
                ..now
            },
        })
    }

    /// Whether the checks of the video this thread works for are done by a
    /// model apart from the one that writes (#788). The writer's own model
    /// named as the checker is not apart. One that is no longer offered is:
    /// nothing checks in its place.
    pub(crate) fn checks_apart(&self) -> bool {
        let writer = self.now();
        let _checking = self.checking();
        if !checking_now() {
            return false;
        }
        let gone = writing_now().is_some_and(|model| offered(&model).is_none());
        let checker = self.now();
        gone || (checker.text, checker.main_model()) != (writer.text, writer.main_model())
    }

    pub(crate) fn research(&self) -> ResearchProvider {
        self.0.read().unwrap_or_else(|e| e.into_inner()).research
    }
}

/// What the key ring hands a text job for "the Claude key" while another
/// provider writes and its key is there. It is no key: the generator
/// sends the provider's real key in its place, and refuses it anywhere
/// else.
pub(crate) fn stand_in(provider: TextProvider) -> Option<ApiKey> {
    let text = match provider {
        TextProvider::Claude => return None,
        TextProvider::OpenAi => "bardo-text-provider-openai",
        TextProvider::Google => "bardo-text-provider-google",
    };
    Some(ApiKey::parse(Provider::Claude, text).expect("a valid stand-in key"))
}

/// The text provider `key` stands in for, when it is a stand-in.
pub(crate) fn stands_in_for(key: &ApiKey) -> Option<TextProvider> {
    TextProvider::ALL
        .into_iter()
        .find(|provider| stand_in(*provider).is_some_and(|stand_in| stand_in == *key))
}

/// What this thread does its text with.
#[derive(Clone, Default)]
struct Working {
    /// The text model of the video it works for (#607); `None` writes with
    /// Settings'. The checker's while it checks.
    writes: Option<TextModelRef>,
    /// Who checks for that video (#787); `None` is Settings' checker.
    checker: Option<Checker>,
    /// Whether `writes` is a checker of its own, not the writer.
    checks: bool,
}

thread_local! {
    static WORKING: std::cell::RefCell<Working> = std::cell::RefCell::default();
}

fn stand(working: Working) -> Writing {
    Writing {
        previous: WORKING.with(|now| now.replace(working)),
        _thread: std::marker::PhantomData,
    }
}

/// Has this thread write with `model` (Settings' with `None`), and check
/// with it too, until the guard is dropped; what stood before is back then.
/// A job and the screen that prices it both run under a guard, so what is
/// priced, whose key is checked and who writes are the same.
#[must_use = "the model stands only while the guard is held"]
pub fn writing_with(model: Option<TextModelRef>) -> Writing {
    working_with(model, Some(Checker::SameAsWriter))
}

/// [`writing_with`] for a video whose checks `checker` does (#787):
/// Settings' with `None`.
#[must_use = "the models stand only while the guard is held"]
pub fn working_with(model: Option<TextModelRef>, checker: Option<Checker>) -> Writing {
    stand(Working {
        writes: model,
        checker,
        checks: false,
    })
}

/// The guard of [`writing_with`]. Guards are dropped in the reverse order
/// they are made, on the thread that made them.
pub struct Writing {
    previous: Working,
    _thread: std::marker::PhantomData<*const ()>,
}

impl Drop for Writing {
    fn drop(&mut self) {
        let previous = std::mem::take(&mut self.previous);
        WORKING.with(|working| *working.borrow_mut() = previous);
    }
}

/// The text model this thread's video writes with, if it names one; the
/// checker's while it checks.
pub(crate) fn writing_now() -> Option<TextModelRef> {
    WORKING.with(|working| working.borrow().writes.clone())
}

/// Whether this thread runs a check with a checker of its own.
pub(crate) fn checking_now() -> bool {
    WORKING.with(|working| working.borrow().checks)
}

thread_local! {
    /// Set while a key is read as it is saved, with no stand-in.
    static AS_SAVED: Cell<bool> = const { Cell::new(false) };
}

/// Whether this thread reads a key as it is saved now.
pub(crate) fn reading_as_saved() -> bool {
    AS_SAVED.with(Cell::get)
}

/// `provider`'s key as it is saved (the job's project's own, else the
/// app's), with no stand-in for the text provider or the Claude plan:
/// what a research is paid with, and what the generator sends in place
/// of a stand-in.
pub(crate) fn key_as_saved(
    secrets: &dyn SecretStore,
    owner: ProfileId,
    provider: Provider,
) -> Result<Option<ApiKey>, SecretStoreError> {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            AS_SAVED.with(|flag| flag.set(self.0));
        }
    }
    let _reset = Reset(AS_SAVED.with(|flag| flag.replace(true)));
    secrets.get(owner, provider)
}

/// The key a research by `provider` is paid with.
pub(crate) fn research_key(
    secrets: &dyn SecretStore,
    owner: ProfileId,
    provider: ResearchProvider,
) -> Result<Option<ApiKey>, SecretStoreError> {
    key_as_saved(secrets, owner, provider.provider())
}

/// A failed text or research request as a job's failure detail, led by
/// the provider that failed it (Claude when it says none).
pub(crate) fn failed_detail(failure: &bardo_domain::ProviderFailure) -> String {
    let name = failure.provider.map_or("Claude", provider_name);
    format!("{name}: {}", failure.detail)
}

/// An answer of `provider` that Bardo cannot use, led by who wrote it as
/// [`failed_detail`] is. An answer read back from a job's checkpoint was
/// written by nobody it remembers, and is not led by a guess (#1055).
pub(crate) fn unusable(
    provider: Option<Provider>,
    why: impl std::fmt::Display,
) -> bardo_domain::JobFailure {
    let detail = match provider {
        Some(provider) => format!("{}: {why}", provider_name(provider)),
        None => why.to_string(),
    };
    bardo_domain::JobFailure::new(bardo_domain::JobFailureKind::UnexpectedAnswer, detail)
}

/// Who the detail of a failed text or research request is led by, as
/// [`failed_detail`], [`unusable`] and a call cut short by a close write it;
/// `None` for one that names nobody.
fn who_failed(failure: &bardo_domain::JobFailure) -> Option<TextProvider> {
    let (name, _) = failure.detail.split_once(": ")?;
    [
        Provider::Claude,
        Provider::OpenAi,
        Provider::ClaudePlan,
        Provider::ChatGptPlan,
        Provider::Gemini,
        Provider::GooglePlan,
    ]
    .into_iter()
    .find(|provider| {
        provider_name(*provider) == name || crate::costs::cut_short_name(*provider) == name
    })
    .and_then(text_of)
}

/// Whose text `provider` is paid for, by its key or by the user's plan;
/// `None` for one that writes none.
pub(crate) fn text_of(provider: Provider) -> Option<TextProvider> {
    Some(match provider {
        Provider::Claude | Provider::ClaudePlan => TextProvider::Claude,
        Provider::OpenAi | Provider::ChatGptPlan => TextProvider::OpenAi,
        Provider::Gemini | Provider::GooglePlan => TextProvider::Google,
        _ => return None,
    })
}

/// Has the texts of this thread that name who writes name `provider` until
/// the guard is dropped: for a text about an answer already given, or
/// refused, whoever writes now (#1055).
#[must_use = "the name stands only while the guard is held"]
pub fn naming(provider: TextProvider) -> Writing {
    let model = TextModelRef::new(provider, main_models(provider)[0]).expect("a valid model id");
    writing_with(Some(model))
}

/// [`naming`] who `failure` came from; who writes now while it does not say.
#[must_use = "the name stands only while the guard is held"]
pub fn naming_who_failed(failure: &bardo_domain::JobFailure) -> Option<Writing> {
    who_failed(failure).map(naming)
}

/// Who answered a text request, as a job's failure detail names them.
pub(crate) fn provider_name(provider: Provider) -> &'static str {
    match provider {
        Provider::OpenAi => "OpenAI",
        Provider::ChatGptPlan => "ChatGPT plan",
        Provider::Gemini | Provider::GooglePlan => "Google",
        _ => "Claude",
    }
}

/// Why a text or research choice was not changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AiChoiceError {
    /// The provider can be picked once its key is saved.
    #[error("no key is saved for {0}")]
    NeedsKey(Provider),
    /// Google does not research on the web in Bardo.
    #[error("the provider does not research on the web")]
    NotOffered,
    /// The model is not one of the provider's main models.
    #[error("the model is not offered")]
    UnknownModel,
    #[error("the choice could not be saved")]
    NotSaved,
}

impl AiChoiceError {
    pub fn message(self) -> crate::Text {
        match self {
            AiChoiceError::NeedsKey(_) => crate::Text::AiChoiceNeedsKey,
            AiChoiceError::NotOffered => crate::Text::ResearchGoogleNotOffered,
            AiChoiceError::UnknownModel | AiChoiceError::NotSaved => crate::Text::AiChoiceNotSaved,
        }
    }
}

impl crate::Bardo {
    /// Who writes text, with which main model, and who researches.
    pub fn ai_choice(&self) -> AiChoice {
        self.claude_route.choice.now()
    }

    /// Whether `provider` can be picked for text: Claude always (its own
    /// key or plan is its route's to say), another once its key is saved.
    pub fn text_provider_ready(&self, provider: TextProvider) -> bool {
        provider == TextProvider::Claude || self.app_key_saved(provider.provider())
    }

    /// Whether `provider` can be picked for research: offered, and its
    /// key saved (Claude's research is paid with its key, never the plan).
    pub fn research_provider_ready(&self, provider: ResearchProvider) -> bool {
        provider.offered()
            && (provider == ResearchProvider::Claude || self.app_key_saved(provider.provider()))
    }

    pub fn app_key_saved(&self, provider: Provider) -> bool {
        matches!(
            self.provider_key(provider).state,
            crate::KeyState::Saved { .. }
        )
    }

    /// Writes every text task with `provider` from the next request on, at
    /// its default main model, and keeps it.
    pub fn set_text_provider(&mut self, provider: TextProvider) -> Result<(), AiChoiceError> {
        if provider == self.profile.text_provider {
            return Ok(());
        }
        if !self.text_provider_ready(provider) {
            return Err(AiChoiceError::NeedsKey(provider.provider()));
        }
        self.save_choice(bardo_domain::UserProfile {
            text_provider: provider,
            text_model: String::new(),
            ..self.profile.clone()
        })
    }

    /// Writes main-model tasks with `model`, one of the text provider's
    /// main models.
    pub fn set_text_model(&mut self, model: &str) -> Result<(), AiChoiceError> {
        let provider = self.profile.text_provider;
        if !main_models(provider).contains(&model) {
            return Err(AiChoiceError::UnknownModel);
        }
        if main_model(provider, &self.profile.text_model) == model {
            return Ok(());
        }
        self.save_choice(bardo_domain::UserProfile {
            text_model: model.to_owned(),
            ..self.profile.clone()
        })
    }

    /// Has `checker` do every AI check from the next one on (#787), unless
    /// a channel or a video says otherwise. What was checked stays.
    pub fn set_checker(&mut self, checker: Checker) -> Result<(), AiChoiceError> {
        if checker == self.profile.checker {
            return Ok(());
        }
        if let Some(model) = checker.model() {
            let option = self
                .checker_options()
                .into_iter()
                .find(|option| option.model == *model)
                .ok_or(AiChoiceError::UnknownModel)?;
            if !option.ready {
                return Err(AiChoiceError::NeedsKey(model.provider().provider()));
            }
        }
        self.save_choice(bardo_domain::UserProfile {
            checker,
            ..self.profile.clone()
        })
    }

    /// Has `model` write and correct the pages of custom scenes from the
    /// next call on (#741), or each video's text model with `None`. The
    /// pages there are stay.
    pub fn set_scene_writing(&mut self, model: Option<TextModelRef>) -> Result<(), AiChoiceError> {
        if model == self.profile.scene_writing {
            return Ok(());
        }
        if let Some(model) = &model
            && !self.scene_writer_ready(model)?
        {
            return Err(AiChoiceError::NeedsKey(model.provider().provider()));
        }
        self.save_choice(bardo_domain::UserProfile {
            scene_writing: model,
            ..self.profile.clone()
        })
    }

    /// Researches with `provider` from the next research on, and keeps it.
    /// The text provider is left as it is.
    pub fn set_research_provider(
        &mut self,
        provider: ResearchProvider,
    ) -> Result<(), AiChoiceError> {
        if provider == self.profile.research_provider {
            return Ok(());
        }
        if !provider.offered() {
            return Err(AiChoiceError::NotOffered);
        }
        if !self.research_provider_ready(provider) {
            return Err(AiChoiceError::NeedsKey(provider.provider()));
        }
        self.save_choice(bardo_domain::UserProfile {
            research_provider: provider,
            ..self.profile.clone()
        })
    }

    /// Whether `provider` can be picked for transcription: ElevenLabs
    /// always (its key is asked for where a capture is imported), Google
    /// once the Gemini key is saved.
    pub fn transcription_provider_ready(
        &self,
        provider: bardo_domain::TranscriptionProvider,
    ) -> bool {
        provider == bardo_domain::TranscriptionProvider::ElevenLabs
            || self.app_key_saved(provider.provider())
    }

    /// Writes down recordings' words with `provider` from the next capture
    /// on (#574); a capture already queued keeps the one it was queued
    /// with.
    pub fn set_transcription_provider(
        &mut self,
        provider: bardo_domain::TranscriptionProvider,
    ) -> Result<(), AiChoiceError> {
        if provider == self.profile.transcription_provider {
            return Ok(());
        }
        if !self.transcription_provider_ready(provider) {
            return Err(AiChoiceError::NeedsKey(provider.provider()));
        }
        self.save_choice(bardo_domain::UserProfile {
            transcription_provider: provider,
            ..self.profile.clone()
        })
    }

    /// Reads with `model` from the next narration or voice sample made with
    /// an ElevenLabs voice (#732); a narration already queued keeps the
    /// model it was queued with. Both models use the same key.
    pub fn set_narration_model(
        &mut self,
        model: bardo_domain::NarrationModel,
    ) -> Result<(), AiChoiceError> {
        if model == self.profile.narration_model {
            return Ok(());
        }
        self.save_choice(bardo_domain::UserProfile {
            narration_model: model,
            ..self.profile.clone()
        })
    }

    /// Whether `provider` can be picked to analyse reference videos'
    /// files: Google always (its key is asked for when a video is added),
    /// OpenAI once its key is saved.
    pub fn video_analysis_provider_ready(
        &self,
        provider: bardo_domain::VideoAnalysisProvider,
    ) -> bool {
        provider == bardo_domain::VideoAnalysisProvider::Google
            || self.app_key_saved(provider.provider())
    }

    /// Analyses reference videos' files with `provider` from the next
    /// learning on (#588); a learning already queued keeps the one it was
    /// queued with. YouTube links stay with Google.
    pub fn set_video_analysis_provider(
        &mut self,
        provider: bardo_domain::VideoAnalysisProvider,
    ) -> Result<(), AiChoiceError> {
        if provider == self.profile.video_analysis_provider {
            return Ok(());
        }
        if !self.video_analysis_provider_ready(provider) {
            return Err(AiChoiceError::NeedsKey(provider.provider()));
        }
        self.save_choice(bardo_domain::UserProfile {
            video_analysis_provider: provider,
            ..self.profile.clone()
        })
    }

    pub(crate) fn save_choice(
        &mut self,
        updated: bardo_domain::UserProfile,
    ) -> Result<(), AiChoiceError> {
        self.profiles
            .save(&updated)
            .map_err(|_| AiChoiceError::NotSaved)?;
        self.claude_route.choice.set(AiChoice::of(&updated));
        self.catalog
            .set_who_works(updated.text_provider, updated.research_provider);
        self.profile = updated;
        Ok(())
    }
}

/// The longest answer, in tokens, a request to `provider` can say it
/// needs: half of what its models write, as on Claude
/// ([`bardo_ai::claude::longest_answer`]). A longer one would be cut,
/// paid and lost.
pub(crate) fn longest_answer(provider: TextProvider) -> u64 {
    match provider {
        TextProvider::Claude => bardo_ai::claude::longest_answer(),
        TextProvider::OpenAi => u64::from(bardo_ai::openai::MAX_OUTPUT_TOKENS) / 2,
        TextProvider::Google => u64::from(bardo_ai::gemini_text::MAX_OUTPUT_TOKENS) / 2,
    }
}

/// The name of a main model, or of one that transcribes, as people call it.
/// OpenAI answers with the day of the version that wrote
/// (`gpt-6.2-sol-2026-11-20`), which is the same model to people.
pub fn model_name(model: &str) -> &str {
    match without_date(model) {
        bardo_ai::claude::MODEL => "Claude Opus 5.6",
        "gpt-6.2-sol" => "GPT-6.2 Sol",
        "gpt-6.3-astra" => "GPT-6.3 Astra",
        "gemini-4-neon" => "Gemini 4 Neon",
        "gemini-4-carbon" => "Gemini 4 Carbon",
        "gemini-helium" => "Gemini Helium",
        bardo_ai::claude::QUICK_MODEL => "Claude Haiku 5.5",
        bardo_ai::openai::QUICK_MODEL => "GPT-6 Luna",
        bardo_ai::gemini_text::QUICK_MODEL => "Gemini 3.5 Flash-Lite",
        bardo_ai::elevenlabs::TRANSCRIPTION_MODEL => "Scribe v3",
        bardo_ai::gemini_transcribe::MODEL => "Gemini Transcribe",
        _ => model,
    }
}

/// `model` without the day at its end, if it has one.
fn without_date(model: &str) -> &str {
    let mut parts = model.rsplitn(4, '-');
    let (day, month, year) = (parts.next(), parts.next(), parts.next());
    let digits = |part: Option<&str>, count: usize| {
        part.is_some_and(|p| p.len() == count && p.bytes().all(|b| b.is_ascii_digit()))
    };
    match parts.next() {
        Some(name) if digits(day, 2) && digits(month, 2) && digits(year, 4) => name,
        _ => model,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_main_model_has_a_name_people_use() {
        for provider in TextProvider::ALL {
            for model in main_models(provider) {
                assert_ne!(model_name(model), *model);
            }
        }
    }

    #[test]
    fn a_model_with_the_day_of_its_version_keeps_its_name() {
        assert_eq!(model_name("gpt-6.2-sol-2026-11-20"), "GPT-6.2 Sol");
        assert_eq!(model_name("gpt-9-2026-11-20"), "gpt-9-2026-11-20");
        assert_eq!(model_name("2026-11-20"), "2026-11-20");
        assert_eq!(model_name("claude-opus-5-6"), "Claude Opus 5.6");
    }

    #[test]
    fn a_provider_that_writes_less_takes_shorter_answers() {
        assert_eq!(longest_answer(TextProvider::Claude), 64_000);
        assert_eq!(longest_answer(TextProvider::Google), 32_768);
        assert!(longest_answer(TextProvider::OpenAi) >= 64_000);
    }

    #[test]
    fn a_saved_main_model_is_read_through_its_provider() {
        assert_eq!(main_model(TextProvider::OpenAi, ""), "gpt-6.2-sol");
        assert_eq!(
            main_model(TextProvider::OpenAi, "gpt-6.3-astra"),
            "gpt-6.3-astra"
        );
        assert_eq!(main_model(TextProvider::OpenAi, "o3"), "gpt-6.2-sol");
        assert_eq!(
            main_model(TextProvider::Google, "gpt-6.3-astra"),
            "gemini-4-neon",
            "another provider's model is the default"
        );
        assert_eq!(
            main_model(TextProvider::Google, "gemini-4-argon"),
            "gemini-4-carbon"
        );
        assert_eq!(
            main_model(TextProvider::Claude, "gpt-6.3-astra"),
            bardo_ai::claude::MODEL
        );
        assert_eq!(
            model_id(TextProvider::OpenAi, "gpt-6.3-astra", TextModel::Quick),
            "gpt-6-luna"
        );
        assert_eq!(
            model_id(TextProvider::Google, "", TextModel::Quick),
            "gemini-3.5-flash-lite"
        );
        assert_eq!(
            model_id(TextProvider::Claude, "", TextModel::Quick),
            bardo_ai::claude::QUICK_MODEL
        );
    }

    #[test]
    fn stand_ins_name_their_provider_and_no_real_key_is_one() {
        assert_eq!(stand_in(TextProvider::Claude), None);
        for provider in [TextProvider::OpenAi, TextProvider::Google] {
            assert_eq!(stands_in_for(&stand_in(provider).unwrap()), Some(provider));
        }
        let real = ApiKey::parse(Provider::Claude, "sk-ant-api03-test-key-0001").unwrap();
        assert_eq!(stands_in_for(&real), None);
    }

    #[test]
    fn research_runs_on_the_picked_openai_model_only_when_openai_writes() {
        let mut choice = AiChoice {
            text: TextProvider::OpenAi,
            text_model: "gpt-6.3-astra".into(),
            research: ResearchProvider::OpenAi,
            picture: None,
            transcription: Default::default(),
            narration: Default::default(),
            video_analysis: Default::default(),
            channel_only: false,
            settings_text: None,
            checker: Checker::SameAsWriter,
            scene_writing: None,
        };
        assert_eq!(
            research_model(ResearchProvider::OpenAi, &choice),
            "gpt-6.3-astra"
        );
        choice.text = TextProvider::Google;
        assert_eq!(
            research_model(ResearchProvider::OpenAi, &choice),
            "gpt-6.2-sol"
        );
    }

    #[test]
    fn a_videos_text_model_leaves_the_research_on_settings_model() {
        let handle = AiChoiceHandle::default();
        handle.set(AiChoice {
            text: TextProvider::OpenAi,
            text_model: "gpt-6.2-sol".into(),
            research: ResearchProvider::OpenAi,
            ..AiChoice::default()
        });
        let astra = TextModelRef::new(TextProvider::OpenAi, "gpt-6.3-astra").unwrap();
        let _writing = writing_with(Some(astra));
        let choice = handle.now();
        assert_eq!(choice.main_model(), "gpt-6.3-astra");
        assert_eq!(
            research_model(ResearchProvider::OpenAi, &choice),
            "gpt-6.2-sol"
        );
    }

    #[test]
    fn a_check_stands_on_the_checker_and_leaves_the_writer_behind_it() {
        let handle = AiChoiceHandle::default();
        let of = |provider, model| TextModelRef::new(provider, model).unwrap();
        let astra = of(TextProvider::OpenAi, "gpt-6.3-astra");
        let helium = of(TextProvider::Google, "gemini-helium");
        let named = |model: &TextModelRef| Some(Checker::Model(model.clone()));
        handle.set(AiChoice {
            checker: Checker::Model(helium.clone()),
            ..AiChoice::default()
        });
        // (the video's writer, its or its channel's checker, who checks)
        for (writer, checker, checks) in [
            (None, None, Some(&helium)),
            (Some(&astra), None, Some(&helium)),
            (None, Some(Checker::SameAsWriter), None),
            (Some(&astra), Some(Checker::SameAsWriter), Some(&astra)),
            (Some(&helium), named(&astra), Some(&astra)),
            (Some(&astra), named(&astra), Some(&astra)),
        ] {
            let _working = working_with(writer.cloned(), checker.clone());
            {
                let _checking = handle.checking();
                assert_eq!(writing_now().as_ref(), checks, "{writer:?} {checker:?}");
                assert_eq!(checking_now(), checker != Some(Checker::SameAsWriter));
                let _again = handle.checking();
                assert_eq!(writing_now().as_ref(), checks, "held twice");
            }
            assert_eq!(writing_now().as_ref(), writer);
            assert!(!checking_now());
        }
    }

    #[test]
    fn a_choice_nobody_offers_names_no_other_model() {
        let of = |provider, model| TextModelRef::new(provider, model).unwrap();
        let astra = of(TextProvider::OpenAi, "gpt-6.3-astra");
        assert_eq!(offered(&astra), Some(astra.clone()));
        assert_eq!(offered(&of(TextProvider::OpenAi, "gpt-9")), None);
        assert_eq!(offered(&of(TextProvider::Google, "gpt-6.3-astra")), None);
        assert_eq!(
            offered(&of(TextProvider::Claude, "claude-older")),
            Some(claude())
        );
    }

    #[test]
    fn a_failure_tells_who_it_came_from_or_nobody() {
        for (provider, writer) in [
            (Provider::Claude, TextProvider::Claude),
            (Provider::ClaudePlan, TextProvider::Claude),
            (Provider::OpenAi, TextProvider::OpenAi),
            (Provider::ChatGptPlan, TextProvider::OpenAi),
            (Provider::Gemini, TextProvider::Google),
            (Provider::GooglePlan, TextProvider::Google),
        ] {
            let failure = unusable(Some(provider), "no title");
            assert_eq!(who_failed(&failure), Some(writer), "{}", failure.detail);
            let cut_short = bardo_domain::JobFailure::new(
                bardo_domain::JobFailureKind::AnswerLost,
                format!("{}: closed", crate::costs::cut_short_name(provider)),
            );
            assert_eq!(who_failed(&cut_short), Some(writer), "{}", cut_short.detail);
        }
        let nobody = unusable(None, "the answer: is cut");
        assert_eq!(nobody.detail, "the answer: is cut");
        assert_eq!(who_failed(&nobody), None);
    }
}
