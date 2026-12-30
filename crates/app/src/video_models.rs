//! The models each video is made with (#607, ADR-0061 as amended).
//!
//! A video follows its channel's text, picture and clip models, and the
//! channel follows Settings, until the user picks another for that video
//! ([`bardo_domain::VideoModels`]). Every place that needs one of them
//! finds it here:
//!
//! - the **text** model through [`crate::text_choice::writing_with`]: the
//!   thread that works for a video (its job, or the screen that prices the
//!   work and checks its key) writes with the video's text model, and the
//!   key ring, the cost book and the generators all follow;
//! - the **checker** of its AI checks (#787) beside it, by the same guard:
//!   a check takes [`AiChoiceHandle::checking`] on top;
//! - the **picture** model through [`crate::pictures::PictureChoice`];
//! - the **clip** model through [`Bardo::video_clip_model`], below a
//!   scene's own and above the way to produce;
//! - the **motion guide renderer** through [`Bardo::guide_pick_for`].
//!
//! With *Each video can have its own models* off (Settings › Who does the work), what
//! videos picked is kept and not used. Nothing here switches a model by
//! itself: a choice whose key is gone stops the work with that reason.

use std::sync::Arc;

use bardo_domain::{
    ChannelRepository, Checker, ClipModel, ClipModelRef, CostPurpose, GuideRendererId,
    ImageModelRef, Money, Provider, RepositoryError, TextModelRef, TextProvider, ThemeRepository,
    VideoModels, VideoProject, VideoProjectId,
};

use crate::costs::PlannedCall;
use crate::text_choice::{
    AiChoiceHandle, Writing, main_model, main_models, working_with, writing_with,
};
use crate::{AppError, Bardo, KeyState, PictureOption, Text};

/// Reads what a video is made with, for job handlers and the app alike.
#[derive(Clone)]
pub(crate) struct ModelsOfVideos {
    pub(crate) choice: AiChoiceHandle,
    pub(crate) themes: Arc<dyn ThemeRepository>,
    pub(crate) channels: Arc<dyn ChannelRepository>,
}

impl ModelsOfVideos {
    /// What `video` picked for itself and is made with now: nothing while
    /// the setting is off.
    pub(crate) fn own(&self, video: VideoProjectId) -> Result<VideoModels, RepositoryError> {
        if self.choice.channel_only() {
            return Ok(VideoModels::default());
        }
        self.themes.own_models(video)
    }

    /// Who writes `video`'s text and who checks it (#787): its own choice,
    /// else its channel's (or what a loose video holds); `None` follows
    /// Settings.
    fn text_and_checker(
        &self,
        video: VideoProjectId,
    ) -> Result<(Option<TextModelRef>, Option<Checker>), RepositoryError> {
        let own = self.own(video)?;
        if own.text.is_some() && own.checker.is_some() {
            return Ok((own.text, own.checker));
        }
        let details = match self.themes.project(video)? {
            Some(project) => crate::loose::details_of(&*self.themes, &*self.channels, &project)?,
            None => None,
        };
        let details = details.as_ref();
        Ok((
            own.text
                .or_else(|| details.and_then(|details| details.text_model().cloned())),
            own.checker
                .or_else(|| details.and_then(|details| details.checker().cloned())),
        ))
    }

    /// Has this thread write for `video`, and check with its checker, until
    /// the guard is dropped.
    pub(crate) fn writing_for(&self, video: VideoProjectId) -> Result<Writing, RepositoryError> {
        let (text, checker) = self.text_and_checker(video)?;
        Ok(working_with(text, checker))
    }

    /// Has this thread write for the video a job's `payload` names, and
    /// check with its checker, until the guard is dropped; a job of no
    /// video works with Settings'.
    pub(crate) fn writing_for_job(&self, payload: &str) -> Result<Writing, RepositoryError> {
        let (text, checker) = match video_of_payload(payload) {
            Some(video) => self.text_and_checker(video)?,
            None => (None, None),
        };
        Ok(working_with(text, checker))
    }
}

/// The video a job is for: its payload's `project`, as the queue's store
/// reads it.
pub(crate) fn video_of_payload(payload: &str) -> Option<VideoProjectId> {
    let payload: serde_json::Value = serde_json::from_str(payload).ok()?;
    let id = payload.get("project")?.as_str()?;
    uuid::Uuid::parse_str(id).ok().map(VideoProjectId::from)
}

/// A text model as the choices offer it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextOption {
    pub model: TextModelRef,
    /// Whether its provider's key is saved, or its plan signed in and
    /// first: only then can it be picked.
    pub ready: bool,
    /// What one script with it is estimated at; `None` on a plan, or with
    /// no rate.
    pub per_script: Option<Money>,
    /// Whether a plan writes it, at no charge per request.
    pub on_plan: bool,
}

/// A model the AI checks can be done with (#787).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckerOption {
    pub model: TextModelRef,
    /// As a [`TextOption`]'s: only a ready one can be picked.
    pub ready: bool,
    /// What checking one script with it is estimated at; `None` on a plan,
    /// or with no rate.
    pub per_check: Option<Money>,
    pub on_plan: bool,
}

/// A clip model as a video's settings offer it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipOption {
    pub model: ClipModel,
    pub ready: bool,
    /// What one five-second clip (or the shortest it makes, when longer)
    /// is estimated at, when a rate covers it.
    pub per_clip: Option<Money>,
    /// The length `per_clip` is for.
    pub seconds: u32,
}

/// Where a model a video is made with comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelFrom {
    /// The user picked it for this video.
    Video,
    /// The way to produce names it (clips only).
    Mode,
    /// The video's channel names it, or what a loose video holds.
    Channel,
    /// Settings, or the catalog's default.
    Settings,
}

/// The models a video is made with and what it could be made with: what
/// the video's settings and its header show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoModelsView {
    /// What the video picked, as saved.
    pub own: VideoModels,
    /// Whether the setting lets a video have its own.
    pub allowed: bool,
    pub text: TextModelRef,
    pub text_from: ModelFrom,
    /// What following would write with.
    pub text_followed: TextModelRef,
    pub texts: Vec<TextOption>,
    /// Who checks what is written for the video (#787): a retired model
    /// as its replacement.
    pub checker: Checker,
    pub checker_from: ModelFrom,
    /// What following would check with.
    pub checker_followed: Checker,
    pub checkers: Vec<CheckerOption>,
    /// `None` when the choice in force is one nobody offers any more.
    pub picture: Option<ImageModelRef>,
    pub picture_followed: Option<ImageModelRef>,
    pub pictures: Vec<PictureOption>,
    pub clip: Option<ClipModelRef>,
    pub clip_from: ModelFrom,
    pub clip_followed: Option<ClipModelRef>,
    pub clips: Vec<ClipOption>,
    /// The renderers that are on, and what following does (`None`: asked
    /// for each guide).
    pub guides: Vec<GuideRendererId>,
    pub guide_followed: Option<GuideRendererId>,
}

/// Why a video's model was not changed.
#[derive(Debug, thiserror::Error)]
pub enum VideoModelsError {
    #[error("video not found")]
    VideoNotFound,
    /// Settings has every video made with its channel's models.
    #[error("videos follow their channel's models")]
    Off,
    /// The model can be picked once its provider's key is saved.
    #[error("no key is saved for {0}")]
    NeedsKey(Provider),
    #[error("the model is not offered")]
    NotOffered,
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl From<AppError> for VideoModelsError {
    fn from(error: AppError) -> Self {
        let AppError::Repository(error) = error;
        Self::Repository(error)
    }
}

impl VideoModelsError {
    pub fn message(&self) -> Text {
        match self {
            Self::NeedsKey(provider) => Text::VideoModelsNeedsKey(*provider),
            Self::Off => Text::VideoModelsOff,
            Self::VideoNotFound | Self::NotOffered | Self::Repository(_) => {
                Text::VideoModelsNotSaved
            }
        }
    }
}

/// The clip length a clip model's price is given for in a list, when the
/// model makes it.
const LISTED_CLIP: std::time::Duration = std::time::Duration::from_secs(5);

/// A video's own clip model as it is offered now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OwnClip {
    /// The video follows its way to produce and its channel.
    Follows,
    /// The model, and the name of the retired one it takes the place of.
    Is(Box<ClipModel>, Option<String>),
    /// Nobody offers the model picked: its scenes have none until the user
    /// picks another.
    Gone,
}

impl Bardo {
    /// Has this thread write with `video`'s text model until the guard is
    /// dropped: its estimates, key checks and the texts that name who
    /// writes. A choice that cannot be read leaves Settings' here, and
    /// stops the video's jobs.
    pub fn writing_for(&self, video: VideoProjectId) -> Writing {
        let (text, checker) = self
            .video_choices
            .text_and_checker(video)
            .unwrap_or_else(|error| {
                tracing::warn!(%video, "could not read the video's text model: {error}");
                (None, None)
            });
        working_with(text, checker)
    }

    /// `writing_for` the video `job` is for.
    pub(crate) fn writing_for_job(&self, job: &bardo_domain::Job) -> Writing {
        match video_of_payload(job.payload()) {
            Some(video) => self.writing_for(video),
            None => working_with(None, None),
        }
    }

    /// `writing_for` a video `channel` is about to have.
    pub(crate) fn writing_for_channel(
        &self,
        channel: bardo_domain::ChannelId,
    ) -> Result<Writing, RepositoryError> {
        let channel = self.channels.get(channel)?;
        let details = channel.as_ref().map(|channel| &channel.details);
        Ok(working_with(
            details.and_then(|details| details.text_model().cloned()),
            details.and_then(|details| details.checker().cloned()),
        ))
    }

    /// Who will do the AI checks of a video started with `details`, by
    /// name: its channel's checker, or the model that will write it.
    pub(crate) fn checker_of_new_video(&self, details: &bardo_domain::ChannelDetails) -> Checker {
        let checker = details
            .checker()
            .cloned()
            .unwrap_or_else(|| self.profile.checker.clone());
        match checker {
            Checker::SameAsWriter => {
                Checker::Model(details.text_model().cloned().unwrap_or_else(|| {
                    text_model(self.profile.text_provider, &self.profile.text_model)
                }))
            }
            named => named,
        }
    }

    /// Whether a video may have models of its own.
    pub fn models_per_video(&self) -> bool {
        self.profile.models_per_video
    }

    /// Lets each video have its own models, or has every video made with
    /// its channel's. What videos picked is kept either way.
    pub fn set_models_per_video(&mut self, on: bool) -> Result<(), crate::AiChoiceError> {
        if on == self.profile.models_per_video {
            return Ok(());
        }
        self.save_choice(bardo_domain::UserProfile {
            models_per_video: on,
            ..self.profile.clone()
        })
    }

    /// What `video` picked for itself and is made with now.
    pub fn models_of(&self, video: VideoProjectId) -> Result<VideoModels, RepositoryError> {
        self.video_choices.own(video)
    }

    /// `video`'s own clip model, before the way to produce and the
    /// channel's.
    pub(crate) fn own_clip(
        &self,
        models: &[ClipModel],
        video: VideoProjectId,
    ) -> Result<OwnClip, RepositoryError> {
        let Some(own) = self.video_choices.own(video)?.clip else {
            return Ok(OwnClip::Follows);
        };
        Ok(
            match crate::clips::saved_clip_model(models, &self.retired_clip_models(), &own) {
                Some((model, replaces)) => OwnClip::Is(Box::new(model), replaces),
                None => OwnClip::Gone,
            },
        )
    }

    /// The model of `video`'s clips that no scene and no way to produce
    /// names: its own, else its channel's.
    pub(crate) fn video_clip_model(
        &self,
        models: &[ClipModel],
        video: &VideoProject,
    ) -> Result<Option<ClipModel>, RepositoryError> {
        match self.own_clip(models, video.id)? {
            OwnClip::Is(model, _) => Ok(Some(*model)),
            OwnClip::Gone => Ok(None),
            OwnClip::Follows => self.channel_clip_model(models, video),
        }
    }

    /// Which renderer draws `video`'s guides: its own while that one is
    /// on, else Settings'.
    pub fn guide_pick_for(
        &self,
        video: VideoProjectId,
    ) -> Result<bardo_domain::GuidePick, RepositoryError> {
        let settings = self.profile.guide_renderers;
        Ok(match self.video_choices.own(video)?.guide {
            Some(renderer) if settings.is_on(renderer) => bardo_domain::GuidePick::Use(renderer),
            _ => settings.pick(),
        })
    }

    /// A text model as a choice names it today: a retired one is read as
    /// the model in its place, and one nobody offers stays as it is.
    pub fn text_model_now(&self, saved: &TextModelRef) -> TextModelRef {
        crate::text_choice::offered(saved).unwrap_or_else(|| saved.clone())
    }

    /// The text model Settings names, which a channel follows.
    pub fn settings_text_model(&self) -> TextModelRef {
        self.text_model_now(&text_model(
            self.profile.text_provider,
            &self.profile.text_model,
        ))
    }

    /// Whether `model` is one of its provider's main models today.
    pub fn offers_text_model(&self, model: &TextModelRef) -> bool {
        main_models(model.provider()).contains(&model.model())
    }

    /// A checker as a choice names it today (#787), as
    /// [`Self::text_model_now`] reads a text model.
    pub fn checker_now(&self, saved: &Checker) -> Checker {
        crate::text_choice::offered_checker(saved).unwrap_or_else(|| saved.clone())
    }

    /// The checker Settings names, which a channel follows.
    pub fn settings_checker(&self) -> Checker {
        self.checker_now(&self.profile.checker)
    }

    /// Whether `checker` can check today: the writer, or a main model its
    /// provider offers.
    pub fn offers_checker(&self, checker: &Checker) -> bool {
        checker
            .model()
            .is_none_or(|model| self.offers_text_model(model))
    }

    /// Every text model Bardo offers, each with whether it can write now
    /// for the open project and what a script with it is estimated at.
    pub fn text_options(&self) -> Vec<TextOption> {
        self.models_priced(CostPurpose::Script)
            .map(|(model, ready, per_script, on_plan)| TextOption {
                model,
                ready,
                per_script,
                on_plan,
            })
            .collect()
    }

    /// The same models as checkers (#787), each with what checking one
    /// script with it is estimated at.
    pub fn checker_options(&self) -> Vec<CheckerOption> {
        self.models_priced(CostPurpose::DossierCheck)
            .map(|(model, ready, per_check, on_plan)| CheckerOption {
                model,
                ready,
                per_check,
                on_plan,
            })
            .collect()
    }

    /// Every model that can write scenes, whether it can be used now and
    /// whether a plan makes it. As [`Self::scene_writer_ready`].
    pub(crate) fn scene_writers(&self) -> Vec<(TextModelRef, bool, bool)> {
        self.models_priced(CostPurpose::CustomScenes)
            .map(|(model, ready, _, on_plan)| (model, ready, on_plan))
            .collect()
    }

    /// Whether `model` can write scenes now. All of a provider's main
    /// models read pictures, as that work needs; its quick ones are not
    /// offered.
    pub(crate) fn scene_writer_ready(
        &self,
        model: &TextModelRef,
    ) -> Result<bool, crate::AiChoiceError> {
        self.models_priced(CostPurpose::CustomScenes)
            .find(|(offered, ..)| offered == model)
            .map(|(_, ready, ..)| ready)
            .ok_or(crate::AiChoiceError::UnknownModel)
    }

    /// Every main text model, whether it can be used now for the open
    /// project, what one call for `purpose` with it is estimated at, and
    /// whether a plan makes it.
    fn models_priced(
        &self,
        purpose: CostPurpose,
    ) -> impl Iterator<Item = (TextModelRef, bool, Option<Money>, bool)> + '_ {
        let rates = self.cost_book.rates().ok();
        TextProvider::ALL
            .into_iter()
            .flat_map(|provider| {
                main_models(provider)
                    .iter()
                    .map(move |model| text_model(provider, model))
            })
            .map(move |model| {
                let _writing = writing_with(Some(model.clone()));
                let call = PlannedCall::new(Provider::Claude, purpose, 1);
                let on_plan = !self.cost_book.routed(&call).provider.is_paid();
                let ready = self.work_key_state(Provider::Claude) != KeyState::NotSet;
                let price = (!on_plan)
                    .then(|| self.listed_price(rates.as_ref(), call))
                    .flatten();
                (model, ready, price, on_plan)
            })
    }

    /// Every clip model Bardo offers, each with whether its provider's key
    /// or plan is there for the open project and what a clip costs.
    pub fn clip_options(&self) -> Vec<ClipOption> {
        let rates = self.cost_book.rates().ok();
        self.clip_models()
            .into_iter()
            .map(|model| {
                let seconds = model.durations.fit(LISTED_CLIP, None).seconds;
                let provider = model.id.provider();
                let call = PlannedCall::new(provider, CostPurpose::SceneClip, 1)
                    .with_model(model.id.model())
                    .with_video_seconds(seconds);
                ClipOption {
                    ready: self.work_key_state(provider) != KeyState::NotSet,
                    per_clip: self.listed_price(rates.as_ref(), call),
                    seconds,
                    model,
                }
            })
            .collect()
    }

    /// What one `call` is estimated at, when a rate covers it.
    fn listed_price(
        &self,
        rates: Option<&bardo_domain::RateTable>,
        call: PlannedCall,
    ) -> Option<Money> {
        self.cost_book
            .price_at(rates?, &[call])
            .ok()
            .and_then(|(amount, partial)| (!partial).then_some(amount))
    }

    /// What `video` is made with, and what it could be made with.
    pub fn video_models(&self, video: VideoProjectId) -> Result<VideoModelsView, VideoModelsError> {
        let project = self.video_to_model(video)?;
        let saved = self.themes.own_models(video)?;
        let own = self.video_choices.own(video)?;
        let details = self.video_details(&project)?;

        let channel_text = details
            .as_ref()
            .and_then(|details| details.text_model().cloned());
        let settings = text_model(self.profile.text_provider, &self.profile.text_model);
        let text_followed = self.text_model_now(channel_text.as_ref().unwrap_or(&settings));
        let (text, text_from) = match (&own.text, channel_text) {
            (Some(own), _) => (self.text_model_now(own), ModelFrom::Video),
            (None, Some(_)) => (text_followed.clone(), ModelFrom::Channel),
            (None, None) => (text_followed.clone(), ModelFrom::Settings),
        };

        let channel_checker = details
            .as_ref()
            .and_then(|details| details.checker().cloned());
        let checker_followed =
            self.checker_now(channel_checker.as_ref().unwrap_or(&self.profile.checker));
        let (checker, checker_from) = match (&own.checker, channel_checker) {
            (Some(own), _) => (self.checker_now(own), ModelFrom::Video),
            (None, Some(_)) => (checker_followed.clone(), ModelFrom::Channel),
            (None, None) => (checker_followed.clone(), ModelFrom::Settings),
        };

        let picture_followed = self.pictures.in_force_for_details(details.as_ref()).ok();

        let models = self.clip_models();
        let mode = self.production_mode(&project)?;
        let channel_clip = self.channel_clip_model(&models, &project)?;
        let clip_followed =
            Self::mode_clip_model(mode, project.hook_model, &models, channel_clip.as_ref())
                .map(|model| model.id.clone());
        let (clip, clip_from) = match self.own_clip(&models, video)? {
            OwnClip::Is(model, _) => (Some(model.id.clone()), ModelFrom::Video),
            OwnClip::Gone => (None, ModelFrom::Video),
            OwnClip::Follows => (
                clip_followed.clone(),
                if mode
                    .clip_model(project.hook_model)
                    .is_some_and(|wanted| Some(&wanted) == clip_followed.as_ref())
                {
                    ModelFrom::Mode
                } else if details.is_some_and(|details| details.clip_model().is_some()) {
                    ModelFrom::Channel
                } else {
                    ModelFrom::Settings
                },
            ),
        };

        let renderers = self.profile.guide_renderers;
        Ok(VideoModelsView {
            own: saved,
            allowed: self.profile.models_per_video,
            text,
            text_from,
            text_followed,
            texts: self.text_options(),
            checker,
            checker_from,
            checker_followed,
            checkers: self.checker_options(),
            picture: self.picture_model_for(Some(video)).ok(),
            picture_followed,
            pictures: self.picture_options_for_work(),
            clip,
            clip_from,
            clip_followed,
            clips: self.clip_options(),
            guides: GuideRendererId::ALL
                .into_iter()
                .filter(|id| renderers.is_on(*id) && self.guide_renderer_available(*id))
                .collect(),
            guide_followed: match renderers.pick() {
                bardo_domain::GuidePick::Use(renderer) => Some(renderer),
                _ => None,
            },
        })
    }

    /// Writes `video`'s text with `model` from the next request on, or
    /// with its channel's with `None`. What is written stays.
    pub fn set_video_text_model(
        &self,
        video: VideoProjectId,
        model: Option<TextModelRef>,
    ) -> Result<(), VideoModelsError> {
        if let Some(model) = &model {
            let option = self
                .text_options()
                .into_iter()
                .find(|option| option.model == *model)
                .ok_or(VideoModelsError::NotOffered)?;
            if !option.ready {
                return Err(VideoModelsError::NeedsKey(model.provider().provider()));
            }
        }
        self.save_video_models(video, |own| own.text = model)
    }

    /// Has `checker` do `video`'s AI checks from the next one on (#787),
    /// or its channel's with `None`. What was checked stays.
    pub fn set_video_checker(
        &self,
        video: VideoProjectId,
        checker: Option<Checker>,
    ) -> Result<(), VideoModelsError> {
        if let Some(model) = checker.as_ref().and_then(Checker::model) {
            let option = self
                .checker_options()
                .into_iter()
                .find(|option| option.model == *model)
                .ok_or(VideoModelsError::NotOffered)?;
            if !option.ready {
                return Err(VideoModelsError::NeedsKey(model.provider().provider()));
            }
        }
        self.save_video_models(video, |own| own.checker = checker)
    }

    /// Draws `video`'s pictures with `model` from the next one queued on,
    /// or with its channel's with `None`. What is drawn stays.
    pub fn set_video_picture_model(
        &self,
        video: VideoProjectId,
        model: Option<ImageModelRef>,
    ) -> Result<(), VideoModelsError> {
        if let Some(model) = &model {
            if !self.offers_picture_model(model) {
                return Err(VideoModelsError::NotOffered);
            }
            self.needs_key_of(model.provider())?;
        }
        self.save_video_models(video, |own| own.picture = model)
    }

    /// Animates `video`'s clips with `model` from the next one queued on,
    /// unless a scene has its own, or as its way to produce and its
    /// channel say with `None`. Clips already made stay.
    pub fn set_video_clip_model(
        &self,
        video: VideoProjectId,
        model: Option<ClipModelRef>,
    ) -> Result<(), VideoModelsError> {
        if let Some(model) = &model {
            if !self.offers_clip_model(model) {
                return Err(VideoModelsError::NotOffered);
            }
            self.needs_key_of(model.provider())?;
        }
        self.save_video_models(video, |own| own.clip = model)
    }

    /// Draws `video`'s motion guides with `renderer` from the next one on,
    /// or as Settings says with `None`.
    pub fn set_video_guide_renderer(
        &self,
        video: VideoProjectId,
        renderer: Option<GuideRendererId>,
    ) -> Result<(), VideoModelsError> {
        if renderer.is_some_and(|renderer| {
            !self.profile.guide_renderers.is_on(renderer)
                || !self.guide_renderer_available(renderer)
        }) {
            return Err(VideoModelsError::NotOffered);
        }
        self.save_video_models(video, |own| own.guide = renderer)
    }

    fn needs_key_of(&self, provider: Provider) -> Result<(), VideoModelsError> {
        if self.work_key_state(provider) == KeyState::NotSet {
            return Err(VideoModelsError::NeedsKey(provider));
        }
        Ok(())
    }

    fn save_video_models(
        &self,
        video: VideoProjectId,
        change: impl FnOnce(&mut VideoModels),
    ) -> Result<(), VideoModelsError> {
        if !self.profile.models_per_video {
            return Err(VideoModelsError::Off);
        }
        self.video_to_model(video)?;
        let mut own = self.themes.own_models(video)?;
        change(&mut own);
        Ok(self.themes.set_own_models(video, &own)?)
    }

    fn video_to_model(&self, video: VideoProjectId) -> Result<VideoProject, VideoModelsError> {
        self.themes
            .project(video)?
            .filter(|project| project.owner == self.profile.id)
            .ok_or(VideoModelsError::VideoNotFound)
    }
}

/// `provider`'s main model a saved `model` names, as a reference.
fn text_model(provider: TextProvider, model: &str) -> TextModelRef {
    TextModelRef::new(provider, main_model(provider, model)).expect("an offered model is valid")
}

#[cfg(test)]
mod tests;
