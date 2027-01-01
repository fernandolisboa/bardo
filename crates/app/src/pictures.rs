//! The picture model (#573, ADR-0061 §8).
//!
//! Every picture Bardo draws (a scene, a portrait, a world picture, a
//! thumbnail, a backdrop, a persona's look, a product's concept) is drawn
//! with the **picture model in force**: the video's own choice (#607), else
//! the channel's when the picture is for a video of a channel that has one,
//! else the user's
//! default (Settings › Who does the work), else the
//! catalog's default, Nano Banana 3. A saved choice its provider retired
//! reads as the model the provider names in its place; a choice no
//! provider offers stops the job with that reason, and nothing is drawn
//! with another model by itself. The key the picture is paid with is the
//! key of the model's provider; without it the job fails as missing its
//! key, as before.
//!
//! The app holds one generator per picture provider, behind one
//! [`PictureCatalog`] that lists every provider's models and hands each
//! request to the provider of its model.

use std::borrow::Cow;
use std::sync::Arc;

use bardo_domain::{
    ApiKey, ChannelRepository, CostPurpose, FigureRequest, Figures, GeneratedImage, ImageGenerator,
    ImageModel, ImageModelRef, ImageRequest, JobFailure, JobFailureKind, Metered, Provider,
    ProviderFailure, RetiredImageModel, ThemeRepository, VideoProjectId, draws_figure, model_takes,
    picture_model_in_force,
};

use crate::costs::PlannedCall;

/// Every picture provider's generator, as one: the models of all of them
/// (the first provider's default first, so the catalog's default is Nano
/// Banana 3), and each request sent to the provider of its model.
pub struct PictureCatalog {
    generators: Vec<Arc<dyn ImageGenerator>>,
}

impl PictureCatalog {
    pub fn new(generators: Vec<Arc<dyn ImageGenerator>>) -> Self {
        Self { generators }
    }

    /// Google's and OpenAI's picture models over HTTPS.
    pub fn live() -> Self {
        Self::new(vec![
            Arc::new(bardo_ai::GeminiImages::new()),
            Arc::new(bardo_ai::OpenAiImages::new()),
        ])
    }
}

impl ImageGenerator for PictureCatalog {
    /// The provider of the catalog's default model.
    fn provider(&self) -> Provider {
        self.generators
            .first()
            .map_or(Provider::Gemini, |generator| generator.provider())
    }

    fn models(&self) -> Vec<ImageModel> {
        self.generators
            .iter()
            .flat_map(|generator| generator.models())
            .collect()
    }

    fn retired(&self) -> Vec<RetiredImageModel> {
        self.generators
            .iter()
            .flat_map(|generator| generator.retired())
            .collect()
    }

    fn generate(
        &self,
        key: &ApiKey,
        request: &ImageRequest,
    ) -> Result<GeneratedImage, ProviderFailure> {
        let Some(generator) = self.generators.iter().find(|generator| {
            generator
                .models()
                .iter()
                .any(|model| model.id.model() == request.model)
        }) else {
            // Names the model nobody offers, before anything is sent.
            model_takes(&self.models(), request)?;
            unreachable!("model_takes refuses a model no generator offers");
        };
        generator.generate(key, request)
    }

    fn draw_figure(
        &self,
        key: &ApiKey,
        request: &FigureRequest,
    ) -> Result<GeneratedImage, ProviderFailure> {
        draws_figure(&self.models(), request)?;
        let Some(generator) = self.generators.iter().find(|generator| {
            generator
                .models()
                .iter()
                .any(|model| model.id.model() == request.model)
        }) else {
            unreachable!("draws_figure refuses a model no generator offers");
        };
        generator.draw_figure(key, request)
    }
}

/// Why no picture model is in force.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PictureModelError {
    /// The saved choice (the channel's or the default) is a model no
    /// provider offers any more, with no replacement: the user picks
    /// another.
    #[error("{0} is not a picture model Bardo offers")]
    NotOffered(ImageModelRef),
    /// The video's channel or settings would not read.
    #[error("could not read the video's picture model: {0}")]
    Unreadable(String),
}

impl PictureModelError {
    /// The error a screen reports: `not_offered` for a choice nobody
    /// offers, a repository error for one that would not read.
    pub(crate) fn or_repository<E: From<bardo_domain::RepositoryError>>(self, not_offered: E) -> E {
        match self {
            PictureModelError::NotOffered(_) => not_offered,
            PictureModelError::Unreadable(detail) => {
                E::from(bardo_domain::RepositoryError(detail.into()))
            }
        }
    }
}

impl From<PictureModelError> for JobFailure {
    fn from(error: PictureModelError) -> Self {
        match error {
            PictureModelError::NotOffered(model) => JobFailure::new(
                JobFailureKind::NotAllowed,
                format!(
                    "the picture model {} is no longer offered: choose another for the \
                     video, its channel or in Settings, then try again",
                    model.model()
                ),
            ),
            PictureModelError::Unreadable(detail) => JobFailure::unexpected(detail),
        }
    }
}

/// Finds the picture model in force for a picture, from the job handlers
/// and the app alike.
#[derive(Clone)]
pub(crate) struct PictureChoice {
    pub(crate) images: Arc<dyn ImageGenerator>,
    /// The user's default, as saved (shared with the app's other choices).
    pub(crate) choice: crate::text_choice::AiChoiceHandle,
    pub(crate) themes: Arc<dyn ThemeRepository>,
    pub(crate) channels: Arc<dyn ChannelRepository>,
}

impl PictureChoice {
    /// The model a picture for `video` (a video project, or `None` for
    /// work of no video) is drawn with now.
    pub(crate) fn in_force(
        &self,
        video: Option<VideoProjectId>,
    ) -> Result<ImageModelRef, PictureModelError> {
        let channel = match video {
            Some(video) => self.video_choice(video)?,
            None => None,
        };
        self.resolved(channel.as_ref())
    }

    /// The model a video with `details` that picked none of its own is
    /// drawn with (#607).
    pub(crate) fn in_force_for_details(
        &self,
        details: Option<&bardo_domain::ChannelDetails>,
    ) -> Result<ImageModelRef, PictureModelError> {
        self.resolved(details.and_then(|details| details.picture_model()))
    }

    /// `chosen`, else the user's default, else the catalog's.
    fn resolved(&self, chosen: Option<&ImageModelRef>) -> Result<ImageModelRef, PictureModelError> {
        let default = self.choice.now().picture;
        let models = self.images.models();
        let retired = self.images.retired();
        picture_model_in_force(&models, &retired, chosen, default.as_ref())
            .map(|now| now.model.id.clone())
            .map_err(PictureModelError::NotOffered)
    }

    /// The model a picture in `channel`'s look (a world picture, #337) is
    /// drawn with now: the channel's own choice, else the default.
    pub(crate) fn in_force_for_channel(
        &self,
        channel: Option<bardo_domain::ChannelId>,
    ) -> Result<ImageModelRef, PictureModelError> {
        let chosen = match channel {
            Some(channel) => self
                .channels
                .get(channel)
                .map_err(|error| PictureModelError::Unreadable(error.to_string()))?
                .and_then(|channel| channel.details.picture_model().cloned()),
            None => None,
        };
        self.resolved(chosen.as_ref())
    }

    /// The picture model `video` picked for itself (#607), else the one the
    /// settings it reads name, if any.
    fn video_choice(
        &self,
        video: VideoProjectId,
    ) -> Result<Option<ImageModelRef>, PictureModelError> {
        let unreadable =
            |error: bardo_domain::RepositoryError| PictureModelError::Unreadable(error.to_string());
        if !self.choice.channel_only()
            && let Some(own) = self.themes.own_models(video).map_err(unreadable)?.picture
        {
            return Ok(Some(own));
        }
        let Some(project) = self.themes.project(video).map_err(unreadable)? else {
            return Ok(None);
        };
        Ok(
            crate::loose::details_of(&*self.themes, &*self.channels, &project)
                .map_err(unreadable)?
                .and_then(|details| details.picture_model().cloned()),
        )
    }

    /// Draws `request` with `pen`'s model, paid with its key. The image
    /// comes back under the model it is recorded with ([`drawn_by`]).
    pub(crate) fn draw(
        &self,
        pen: &Pen,
        request: &ImageRequest,
    ) -> Result<GeneratedImage, ProviderFailure> {
        let mut request = request.clone();
        request.model = pen.model.model().to_owned();
        recorded_under(&pen.model, self.images.generate(&pen.key, &request))
    }

    /// [`Self::draw`] for a figure with nothing behind it (#823).
    pub(crate) fn draw_figure(
        &self,
        pen: &Pen,
        mut request: FigureRequest,
    ) -> Result<GeneratedImage, ProviderFailure> {
        request.model = pen.model.model().to_owned();
        recorded_under(&pen.model, self.images.draw_figure(&pen.key, &request))
    }

    /// Whether figures with nothing behind them can be drawn with `model`,
    /// exactly this one: a retired model's replacement draws another face.
    pub(crate) fn draws_figures(&self, model: &ImageModelRef) -> bool {
        self.images
            .models()
            .iter()
            .any(|offered| offered.figures.is_some() && offered.id == *model)
    }

    /// The models that draw them, the one a sheet starts with first: the
    /// catalog's own order, those compared before those that were not.
    pub(crate) fn figure_models(&self) -> Vec<ImageModel> {
        let mut models = self.images.models();
        models.retain(|offered| offered.figures.is_some());
        models.sort_by_key(|offered| offered.figures != Some(Figures::Compared));
        models
    }

    /// What a picture job draws with: the model pinned in its `payload`
    /// when it was queued ([`pin`]), read as offered today, else (a job
    /// queued before #573) the model in force for `video`, with the key of
    /// its provider, read from `secrets`. A job keeps the model its
    /// estimate priced, across a restart and whatever the user picks
    /// meanwhile.
    pub(crate) fn pen(
        &self,
        secrets: &dyn bardo_domain::SecretStore,
        owner: bardo_domain::ProfileId,
        payload: &str,
        video: Option<VideoProjectId>,
    ) -> Result<Pen, JobFailure> {
        Self::pen_with(
            secrets,
            owner,
            self.pinned_or(payload, || self.in_force(video))?,
        )
    }

    /// The model pinned in `payload`, as offered today, else `now`.
    pub(crate) fn pinned_or(
        &self,
        payload: &str,
        now: impl FnOnce() -> Result<ImageModelRef, PictureModelError>,
    ) -> Result<ImageModelRef, PictureModelError> {
        let Some(pinned) = pinned(payload) else {
            return now();
        };
        let models = self.images.models();
        let retired = self.images.retired();
        bardo_domain::current_image_model(&models, &retired, &pinned)
            .map(|offered| offered.model.id.clone())
            .ok_or(PictureModelError::NotOffered(pinned))
    }

    /// `pen` for `model`.
    pub(crate) fn pen_with(
        secrets: &dyn bardo_domain::SecretStore,
        owner: bardo_domain::ProfileId,
        model: ImageModelRef,
    ) -> Result<Pen, JobFailure> {
        let provider = model.provider();
        let key = secrets
            .get(owner, provider)
            .map_err(|e| JobFailure::unexpected(format!("could not read the key: {e}")))?
            .ok_or_else(|| {
                JobFailure::new(
                    JobFailureKind::MissingKey,
                    format!("no {provider} key is saved"),
                )
            })?;
        Ok(Pen { key, model })
    }
}

/// `drawn` under the model it is recorded with ([`drawn_by`]), a failure
/// that was billed too.
fn recorded_under(
    model: &ImageModelRef,
    drawn: Result<GeneratedImage, ProviderFailure>,
) -> Result<GeneratedImage, ProviderFailure> {
    match drawn {
        Ok(mut image) => {
            image.model = drawn_by(model, &image.model);
            Ok(image)
        }
        Err(mut failure) => {
            if let Some(billed) = failure.billed.as_mut() {
                billed.model = drawn_by(model, &billed.model);
            }
            Err(failure)
        }
    }
}

/// The JSON key a picture job's payload pins its model under.
const PINNED: &str = "picture_model";

/// `payload` (a job's JSON object) with `model` pinned in it, so the job
/// draws with the model its estimate priced.
pub(crate) fn pin(payload: String, model: &ImageModelRef) -> String {
    let Ok(serde_json::Value::Object(mut object)) = serde_json::from_str(&payload) else {
        return payload;
    };
    object.insert(
        PINNED.to_owned(),
        serde_json::json!({ "provider": model.provider().code(), "model": model.model() }),
    );
    serde_json::Value::Object(object).to_string()
}

/// The model pinned in a job's `payload`, if any.
pub(crate) fn pinned(payload: &str) -> Option<ImageModelRef> {
    let value: serde_json::Value = serde_json::from_str(payload).ok()?;
    let pinned = value.get(PINNED)?;
    let provider: Provider = pinned.get("provider")?.as_str()?.parse().ok()?;
    ImageModelRef::new(provider, pinned.get("model")?.as_str()?).ok()
}

/// What a picture job draws with: the picture model in force and the key
/// of its provider.
pub(crate) struct Pen {
    pub(crate) key: ApiKey,
    pub(crate) model: ImageModelRef,
}

impl Pen {
    /// The provider that draws.
    pub(crate) fn provider(&self) -> Provider {
        self.model.provider()
    }

    /// The provider as a failure's detail names it.
    pub(crate) fn name(&self) -> &'static str {
        provider_name(self.provider())
    }
}

/// A picture provider as a failure's detail names it.
pub(crate) fn provider_name(provider: Provider) -> &'static str {
    match provider {
        Provider::OpenAi => "OpenAI",
        _ => "Gemini",
    }
}

/// The catalog's default picture model, Nano Banana 3.
pub(crate) fn default_picture() -> ImageModelRef {
    ImageModelRef::new(Provider::Gemini, bardo_ai::gemini::IMAGE_MODEL).expect("a valid model")
}

/// A picture model as the choices offer it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureOption {
    pub model: ImageModel,
    /// Whether its provider's key is saved: only then can it be picked.
    pub ready: bool,
    /// What one scene picture with it is estimated at, when a rate
    /// covers it.
    pub per_picture: Option<bardo_domain::Money>,
}

impl crate::Bardo {
    /// Every picture model Bardo offers, the catalog's default first,
    /// each with whether its provider's key is saved and its price.
    pub fn picture_options(&self) -> Vec<PictureOption> {
        self.pictures
            .images
            .models()
            .into_iter()
            .map(|model| {
                let call = picture_call(&model.id, CostPurpose::SceneImage, 1);
                let per_picture = self
                    .estimate_for(None, &[call])
                    .ok()
                    .and_then(|estimate| estimate.providers.first().and_then(|p| p.amount));
                PictureOption {
                    ready: self.app_key_saved(model.id.provider()),
                    per_picture,
                    model,
                }
            })
            .collect()
    }

    /// `picture_options` for a video of the open project: its own key
    /// makes a model ready too (#607).
    pub(crate) fn picture_options_for_work(&self) -> Vec<PictureOption> {
        let mut options = self.picture_options();
        for option in &mut options {
            option.ready =
                self.work_key_state(option.model.id.provider()) != crate::KeyState::NotSet;
        }
        options
    }

    /// The default picture model in force: the user's choice, or the
    /// catalog's default. `Err` names a saved choice no provider offers.
    pub fn picture_model(&self) -> Result<ImageModelRef, PictureModelError> {
        self.pictures.in_force(None)
    }

    /// The picture model an estimate for `video` prices: the one in
    /// force, or the catalog's default while the saved choice is one no
    /// provider offers (the job then refuses to start, and says why).
    pub(crate) fn estimate_picture_model(&self, video: Option<VideoProjectId>) -> ImageModelRef {
        self.picture_model_for(video).unwrap_or_else(|_| {
            self.pictures
                .images
                .models()
                .first()
                .map(|model| model.id.clone())
                .unwrap_or_else(default_picture)
        })
    }

    /// Who draws `video`'s pictures now (Settings' model with none), as a
    /// text names them: the model's family, and who bills it (#1055).
    pub fn picture_maker(&self, video: Option<VideoProjectId>) -> (String, &'static str) {
        let model = self.estimate_picture_model(video);
        let family = self
            .pictures
            .images
            .models()
            .into_iter()
            .find(|offered| offered.id == model)
            .map_or_else(
                || model.model().to_owned(),
                |offered| offered.name.family().to_owned(),
            );
        (family, provider_name(model.provider()))
    }

    /// Whether the picture model picked for `video` is still offered.
    pub(crate) fn picture_model_offered(
        &self,
        video: VideoProjectId,
    ) -> Result<bool, bardo_domain::RepositoryError> {
        match self.picture_model_for(Some(video)) {
            Ok(_) => Ok(true),
            Err(PictureModelError::NotOffered(_)) => Ok(false),
            Err(error) => Err(bardo_domain::RepositoryError(Box::new(error))),
        }
    }

    /// The model `job` draws `video`'s pictures with when run again: the
    /// one it was queued with, whatever was picked since.
    pub(crate) fn retry_picture_model(
        &self,
        job: &bardo_domain::Job,
        video: VideoProjectId,
    ) -> ImageModelRef {
        self.pictures
            .pinned_or(job.payload(), || self.pictures.in_force(Some(video)))
            .unwrap_or_else(|_| self.estimate_picture_model(Some(video)))
    }

    /// The picture model a picture for `video` is drawn with now.
    pub fn picture_model_for(
        &self,
        video: Option<VideoProjectId>,
    ) -> Result<ImageModelRef, PictureModelError> {
        self.pictures.in_force(video)
    }

    /// Draws every picture with `model` from the next one on, unless a
    /// channel names its own, and keeps it. Only a model Bardo offers,
    /// whose provider's key is saved.
    pub fn set_picture_model(&mut self, model: &ImageModelRef) -> Result<(), crate::AiChoiceError> {
        if !self.offers_picture_model(model) {
            return Err(crate::AiChoiceError::UnknownModel);
        }
        if self.picture_model().as_ref() == Ok(model) {
            return Ok(());
        }
        if !self.app_key_saved(model.provider()) {
            return Err(crate::AiChoiceError::NeedsKey(model.provider()));
        }
        self.save_choice(bardo_domain::UserProfile {
            picture_model: Some(model.clone()),
            ..self.profile.clone()
        })
    }

    /// Whether `model` is one of the catalog's models today.
    pub fn offers_picture_model(&self, model: &ImageModelRef) -> bool {
        self.pictures
            .images
            .models()
            .iter()
            .any(|offered| offered.id == *model)
    }

    /// `model` as offered today: itself, or the model its provider names
    /// in its place when it retired it; `None` when nobody offers it.
    pub fn picture_model_now(&self, model: &ImageModelRef) -> Option<ImageModelRef> {
        let models = self.pictures.images.models();
        let retired = self.pictures.images.retired();
        bardo_domain::current_image_model(&models, &retired, model).map(|now| now.model.id.clone())
    }

    /// The picture model in force for `video`, as an error of the screen
    /// that queues the work: a choice nobody offers, or the model's
    /// provider without its key.
    pub(crate) fn picture_model_ready(
        &self,
        video: Option<VideoProjectId>,
    ) -> Result<ImageModelRef, PictureNotReady> {
        let model = self
            .picture_model_for(video)
            .map_err(PictureNotReady::Model)?;
        if self.work_key_state(model.provider()) == crate::KeyState::NotSet {
            return Err(PictureNotReady::MissingKey(model.provider()));
        }
        Ok(model)
    }
}

/// Why a picture cannot be drawn now, as a screen says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PictureNotReady {
    Model(PictureModelError),
    /// The picture model's provider has no key.
    MissingKey(Provider),
}

/// The model a picture drawn with `asked` is recorded under, in Costs and
/// in its provenance: the catalog's own name for it (OpenAI's names its
/// quality, `gpt-image-2.6-sunburst/high`) when the provider answered as
/// the model asked for, else the provider's own name for what drew it (a
/// dated version, which the rate of its model covers), with the quality
/// the catalog's name carries.
pub(crate) fn drawn_by(asked: &ImageModelRef, answered: &str) -> String {
    let (base, quality) = match asked.model().split_once('/') {
        Some((base, quality)) => (base, Some(quality)),
        None => (asked.model(), None),
    };
    if answered.is_empty() || answered == base || answered == asked.model() {
        return asked.model().to_owned();
    }
    match quality {
        Some(quality) if !answered.contains('/') => format!("{answered}/{quality}"),
        _ => answered.to_owned(),
    }
}

/// Whether a picture recorded under `recorded` was drawn with the catalog
/// entry `planned`: the same name, or a version of it (the provider's
/// dated name) at the same quality.
pub(crate) fn same_picture_model(recorded: &str, planned: &str) -> bool {
    let split = |name: &str| match name.split_once('/') {
        Some((base, quality)) => (base.to_owned(), Some(quality.to_owned())),
        None => (name.to_owned(), None),
    };
    let (recorded, recorded_quality) = split(recorded);
    let (planned, planned_quality) = split(planned);
    recorded_quality == planned_quality && recorded.starts_with(&planned)
}

/// `calls` pictures of `purpose` drawn with `model`, as an estimate plans
/// them.
pub(crate) fn picture_call(model: &ImageModelRef, purpose: CostPurpose, calls: u64) -> PlannedCall {
    let mut call = PlannedCall::new(model.provider(), purpose, calls);
    call.model = Cow::Owned(model.model().to_owned());
    call
}

/// What one picture drawn with `model` uses before Bardo has seen one:
/// each model's own tokens for a 2K picture (read on 2026-12-14). A
/// model the table does not know is taken as the default.
pub(crate) fn first_picture(provider: Provider, model: &str) -> Metered {
    let picture = |input_tokens, output_tokens, image_tokens| Metered {
        input_tokens,
        output_tokens,
        image_tokens,
        ..Metered::default()
    };
    match (provider, model) {
        // Nano Banana Pro: 1,120 image tokens at 2K and about 1,300 of
        // thought.
        (Provider::Gemini, bardo_ai::gemini::NANO_BANANA_PRO) => picture(40, 1_300, 1_120),
        // GPT Image 2.6 at 2048 × 1152 (the frame's shape; the portrait's
        // is smaller): about 3,300 picture tokens at standard quality and
        // 4,000 at fine. All input is recorded at the picture rate.
        (Provider::OpenAi, model) if model.ends_with("/high") => picture(60, 0, 4_000),
        (Provider::OpenAi, _) => picture(60, 0, 3_300),
        // Nano Banana 3, the default, thinks before it draws, billed as
        // text output: 1,680 image tokens at 2K.
        _ => picture(40, 1_000, 1_680),
    }
}

/// [`first_picture`] of a pose of a character (#823), at 1K and with the
/// picture it is drawn from in. OpenAI says what a picture of this size
/// takes at standard quality, but not what one sent to it does: the input
/// is a guess, and no estimate goes under it.
pub(crate) fn first_figure(provider: Provider) -> Metered {
    let (input_tokens, output_tokens, image_tokens) = match provider {
        Provider::OpenAi => (1_700, 0, 1_070),
        // Nano Banana 3, thought through before it is drawn.
        _ => (1_300, 1_100, bardo_ai::gemini_figures::LIST_TOKENS),
    };
    Metered {
        input_tokens,
        output_tokens,
        image_tokens,
        ..Metered::default()
    }
}

/// Whether `purpose` is a picture drawn by a picture model, whose
/// estimate follows the model it is drawn with.
pub(crate) fn is_picture(purpose: CostPurpose, provider: Provider) -> bool {
    match purpose {
        CostPurpose::SceneImage
        | CostPurpose::ThumbnailImage
        | CostPurpose::ShotBackdrop
        | CostPurpose::WorldPicture
        | CostPurpose::PoseSheet => true,
        // Written by the text provider, then drawn.
        CostPurpose::ProductConcept | CostPurpose::PersonaLook => {
            matches!(provider, Provider::Gemini | Provider::OpenAi)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalog_lists_every_provider_and_the_default_first() {
        let catalog = PictureCatalog::live();
        let models = catalog.models();
        assert_eq!(models[0].id.model(), bardo_ai::gemini::IMAGE_MODEL);
        assert!(
            models
                .iter()
                .any(|model| model.id.provider() == Provider::OpenAi)
        );
        assert_eq!(catalog.provider(), Provider::Gemini);
    }

    #[test]
    fn a_model_nobody_offers_is_refused_before_anything_is_sent() {
        let catalog = PictureCatalog::new(Vec::new());
        let key =
            ApiKey::parse(Provider::Gemini, "AIzaSyTestKey0000000000000000000000000").unwrap();
        let failure = catalog
            .generate(
                &key,
                &ImageRequest {
                    model: "imagen-9".to_owned(),
                    prompt: "a lighthouse".to_owned(),
                    shape: bardo_domain::ImageShape::Portrait,
                    references: Vec::new(),
                },
            )
            .unwrap_err();
        assert_eq!(failure.kind, bardo_domain::ProviderFailureKind::NotAllowed);
    }

    #[test]
    fn a_picture_is_recorded_under_the_catalogs_name_for_its_model() {
        let fine = ImageModelRef::new(Provider::OpenAi, "gpt-image-2.6-sunburst/high").unwrap();
        assert_eq!(
            drawn_by(&fine, "gpt-image-2.6-sunburst"),
            "gpt-image-2.6-sunburst/high"
        );
        assert_eq!(
            drawn_by(&fine, "gpt-image-2.6-sunburst-2026-12-01"),
            "gpt-image-2.6-sunburst-2026-12-01/high"
        );
        assert!(same_picture_model(
            "gpt-image-2.6-sunburst-2026-12-01/high",
            "gpt-image-2.6-sunburst/high"
        ));
        assert!(!same_picture_model(
            "gpt-image-2.6-sunburst-2026-12-01/medium",
            "gpt-image-2.6-sunburst/high"
        ));
        assert!(!same_picture_model(
            bardo_ai::gemini::NANO_BANANA_PRO,
            bardo_ai::gemini::IMAGE_MODEL
        ));
        let default = ImageModelRef::new(Provider::Gemini, bardo_ai::gemini::IMAGE_MODEL).unwrap();
        assert_eq!(drawn_by(&default, ""), bardo_ai::gemini::IMAGE_MODEL);
    }

    #[test]
    fn a_job_keeps_the_model_pinned_in_its_payload() {
        let fine = ImageModelRef::new(Provider::OpenAi, "gpt-image-2.6-flare/high").unwrap();
        let payload = pin(r#"{"project":"p"}"#.to_owned(), &fine);
        assert_eq!(pinned(&payload), Some(fine));
        let value: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(value["project"], "p", "the rest is kept");
        assert_eq!(pinned(r#"{"project":"p"}"#), None, "a job from before #573");
    }

    #[test]
    fn each_model_has_its_own_first_guess() {
        let default = first_picture(Provider::Gemini, bardo_ai::gemini::IMAGE_MODEL);
        assert_eq!(default.image_tokens, 1_680);
        let pro = first_picture(Provider::Gemini, bardo_ai::gemini::NANO_BANANA_PRO);
        assert_eq!((pro.image_tokens, pro.output_tokens), (1_120, 1_300));
        let fine = first_picture(Provider::OpenAi, "gpt-image-2.6-flare/high");
        let standard = first_picture(Provider::OpenAi, "gpt-image-2.6-flare/medium");
        assert!(fine.image_tokens > standard.image_tokens);
    }

    mod in_the_app {
        use bardo_domain::{
            ChannelDraft, ChannelRepository, CostPurpose, CostRepository, ImageModelRef, JobState,
            Provider, VideoProject,
        };

        use crate::costs::BudgetConsent;
        use crate::scenes::tests::{GEMINI_KEY, Harness, wait_done};
        use crate::{AiChoiceError, Bardo};

        const OPENAI_KEY: &str = "sk-proj-test-picture-key-0001";

        fn fine() -> ImageModelRef {
            ImageModelRef::new(Provider::OpenAi, "gpt-image-2.6-sunburst/high").unwrap()
        }

        fn pro() -> ImageModelRef {
            ImageModelRef::new(Provider::Gemini, bardo_ai::gemini::NANO_BANANA_PRO).unwrap()
        }

        /// Gives the project's channel its own picture model.
        fn channel_draws_with(
            h: &Harness,
            app: &Bardo,
            project: &VideoProject,
            model: ImageModelRef,
        ) {
            let mut channel = app
                .channels()
                .unwrap()
                .into_iter()
                .find(|channel| Some(channel.id) == project.channel)
                .unwrap();
            channel.details = bardo_domain::ChannelDetails::validate(ChannelDraft {
                picture_model: Some(model),
                ..ChannelDraft::from(&channel.details)
            })
            .unwrap();
            ChannelRepository::save(h.db.as_ref(), &channel).unwrap();
        }

        #[test]
        fn only_a_model_whose_providers_key_is_saved_can_be_the_default() {
            let h = Harness::new();
            let mut app = h.start();
            assert_eq!(app.picture_model(), Ok(super::default_picture()));
            let options = app.picture_options();
            assert_eq!(options[0].model.id, super::default_picture());
            assert!(options[0].ready);
            assert!(options[0].per_picture.is_some(), "a rate prices it");
            let openai = options
                .iter()
                .find(|option| option.model.id == fine())
                .unwrap();
            assert!(!openai.ready, "no OpenAI key yet");

            assert_eq!(
                app.set_picture_model(&fine()),
                Err(AiChoiceError::NeedsKey(Provider::OpenAi))
            );
            let unknown = ImageModelRef::new(Provider::OpenAi, "dall-e-9").unwrap();
            assert_eq!(
                app.set_picture_model(&unknown),
                Err(AiChoiceError::UnknownModel)
            );
            assert_eq!(app.picture_model(), Ok(super::default_picture()));

            app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
            app.set_picture_model(&fine()).unwrap();
            assert_eq!(app.picture_model(), Ok(fine()));
            drop(app);
            // Kept across starts.
            let app = h.start();
            assert_eq!(app.picture_model(), Ok(fine()));
        }

        #[test]
        fn every_scene_is_drawn_with_the_default_paid_with_its_providers_key() {
            let h = Harness::new();
            let mut app = h.start();
            app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
            app.set_picture_model(&fine()).unwrap();
            let (project, plan) = h.drawn_project(&app);

            let requests = h.images.requests.lock().unwrap().clone();
            assert!(!requests.is_empty());
            assert!(
                requests
                    .iter()
                    .all(|request| request.model == fine().model())
            );
            assert!(
                h.images
                    .keys
                    .lock()
                    .unwrap()
                    .iter()
                    .all(|key| key == OPENAI_KEY)
            );
            for scene in plan.scenes() {
                let generation = &scene.image().unwrap().generation;
                assert_eq!(generation.provider, Provider::OpenAi);
                assert_eq!(generation.model, fine().model(), "the model that drew");
            }
            let record =
                h.db.project_costs(project.id)
                    .unwrap()
                    .into_iter()
                    .find(|record| record.purpose == CostPurpose::SceneImage)
                    .unwrap();
            assert_eq!(record.provider, Provider::OpenAi);
            assert_eq!(record.model, fine().model());
        }

        #[test]
        fn a_queued_job_keeps_its_model_whatever_is_picked_after() {
            let h = Harness::new();
            let mut app = h.start();
            app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
            app.set_picture_model(&fine()).unwrap();
            h.drawn_project(&app);
            let job = app
                .jobs()
                .into_iter()
                .find(|job| job.kind() == bardo_domain::JobKind::SceneImages)
                .unwrap();
            assert_eq!(super::pinned(job.payload()), Some(fine()));
            app.set_picture_model(&pro()).unwrap();
            // A retry or a resume of that job still draws with GPT Image.
            assert_eq!(
                app.pictures
                    .pinned_or(job.payload(), || app.picture_model()),
                Ok(fine())
            );
        }

        #[test]
        fn the_whole_videos_estimate_prices_and_asks_for_the_picture_models_key() {
            let h = Harness::new();
            let app = h.start();
            let (project, _) = h.planned_project(&app);
            let before = app.production(project.id).unwrap();
            let economy = |view: &crate::production::ProductionView| {
                view.estimate(bardo_domain::ProductionMode::Economy)
                    .unwrap()
                    .clone()
            };
            assert_eq!(economy(&before).missing_key, None);
            channel_draws_with(&h, &app, &project, fine());
            let after = app.production(project.id).unwrap();
            assert_eq!(economy(&after).missing_key, Some(Provider::OpenAi));
            assert!(economy(&after).remaining > economy(&before).remaining);
        }

        #[test]
        fn a_channels_own_model_leads_over_the_default() {
            let h = Harness::new();
            let app = h.start();
            let (project, _) = h.planned_project(&app);
            channel_draws_with(&h, &app, &project, pro());
            assert_eq!(app.picture_model(), Ok(super::default_picture()));
            assert_eq!(app.picture_model_for(Some(project.id)), Ok(pro()));
            let job = app
                .generate_scene_images(project.id, BudgetConsent::Ask)
                .unwrap();
            let finished = wait_done(&app, job);
            assert_eq!(finished.state(), JobState::Done, "{:?}", finished.failure());
            let requests = h.images.requests.lock().unwrap().clone();
            assert!(
                requests
                    .iter()
                    .all(|request| request.model == pro().model())
            );
            assert!(
                h.images
                    .keys
                    .lock()
                    .unwrap()
                    .iter()
                    .all(|key| key == GEMINI_KEY)
            );
        }

        #[test]
        fn a_channels_model_without_its_key_says_what_is_missing_and_draws_nothing() {
            let h = Harness::new();
            let app = h.start();
            let (project, _) = h.planned_project(&app);
            channel_draws_with(&h, &app, &project, fine());
            let error = app
                .generate_scene_images(project.id, BudgetConsent::Ask)
                .unwrap_err();
            assert!(
                matches!(error, crate::SceneError::MissingKey(Provider::OpenAi)),
                "{error:?}"
            );
            assert!(h.images.requests.lock().unwrap().is_empty());
        }

        #[test]
        fn a_saved_choice_nobody_offers_stops_the_work_and_nothing_takes_its_place() {
            let h = Harness::new();
            let app = h.start();
            let (project, _) = h.planned_project(&app);
            let gone = ImageModelRef::new(Provider::Gemini, "imagen-9").unwrap();
            channel_draws_with(&h, &app, &project, gone.clone());
            assert_eq!(
                app.picture_model_for(Some(project.id)),
                Err(super::PictureModelError::NotOffered(gone))
            );
            let error = app
                .generate_scene_images(project.id, BudgetConsent::Ask)
                .unwrap_err();
            assert!(
                matches!(error, crate::SceneError::PictureModelNotOffered),
                "{error:?}"
            );
            assert!(h.images.requests.lock().unwrap().is_empty());
        }

        #[test]
        fn an_estimate_follows_the_model_in_force() {
            let h = Harness::new();
            let mut app = h.start();
            let default = app.picture_options()[0].per_picture.unwrap();
            app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
            let openai = app
                .picture_options()
                .into_iter()
                .find(|option| option.model.id == fine())
                .unwrap()
                .per_picture
                .unwrap();
            assert!(openai > default, "{openai:?} vs {default:?}");
        }
    }
}
