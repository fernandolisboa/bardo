//! What the screens ask of custom scenes and of the computer's browsers
//! beyond what [`super::actions`] does (#742): the words of a refusal, who
//! writes and who checks, and what each model costs.

use std::path::PathBuf;

use bardo_domain::{
    ChangeOf, Checker, Money, Scene, SubjectError, TextModelRef, TextProvider, VideoProjectId,
};

use super::{CodeKind, CustomSceneError, FilmRoom, writing_calls};
use crate::blender_room::NotReady;
use crate::text_choice::writing_with;
use crate::{Bardo, SceneError, Text};

/// A model that can write custom scenes, for the *Scene writing* menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneWriterOption {
    pub model: TextModelRef,
    /// Whether its provider's key is saved, or its plan signed in and
    /// first: only then can it be picked.
    pub ready: bool,
    /// What a scene it writes and checks usually costs; `None` on a plan,
    /// or with no rate.
    pub per_scene: Option<Money>,
    /// Whether a plan writes it, at no charge per request.
    pub on_plan: bool,
}

impl CustomSceneError {
    /// What the projects screen says.
    pub fn message(&self) -> Text {
        match self {
            CustomSceneError::InAnAd => Text::CustomNotInAd,
            CustomSceneError::Subject(SubjectError::Empty) => Text::CustomSubjectEmpty,
            CustomSceneError::Subject(SubjectError::TooLong(_)) => Text::CustomTooLong,
            CustomSceneError::Nothing => Text::CustomNothing,
            CustomSceneError::Newer => Text::CustomNewer,
            CustomSceneError::WriterGone(_) => Text::CustomWriterGone,
            CustomSceneError::Drawing => Text::ThreeDWriteLaterDrawing,
            CustomSceneError::NotReady(NotReady::Test) => Text::ThreeDNeedsTest,
            CustomSceneError::NotReady(NotReady::Card(_)) => Text::ThreeDCardFailed,
            // The scenes' writer may be another provider than the text's.
            CustomSceneError::Scene(SceneError::MissingKey(provider)) => TextProvider::ALL
                .into_iter()
                .find(|writer| writer.provider() == *provider)
                .map_or(Text::ScenesMissingGeminiKey, Text::CustomMissingKey),
            CustomSceneError::Scene(error) => error.message(),
        }
    }
}

impl Bardo {
    /// The computer's browsers: a handle a background task may own.
    pub fn film_room(&self) -> FilmRoom {
        self.custom.room.clone()
    }

    /// The model that checks the frames of the video this thread works
    /// for, when *AI checks* names one.
    pub(super) fn scene_checker(&self) -> Option<TextModelRef> {
        let _scenes = self.claude_route.choice.writing_scenes();
        let _checking = self.claude_route.choice.checking();
        crate::text_choice::writing_now()
    }

    /// Where the clip of a version of custom `scene` is kept, while it has
    /// one: what *Play* opens. An attempt has none.
    pub fn custom_clip_path(
        &self,
        project: VideoProjectId,
        scene: &Scene,
        of: ChangeOf,
    ) -> Option<PathBuf> {
        let custom = scene.custom()?;
        let clip = match (custom.scene(), of) {
            (Some(scene), of) => scene.version(of)?.clip.as_ref(),
            // A newer Bardo's plays, and that is all.
            (None, ChangeOf::InUse) => custom.clip(),
            (None, _) => None,
        }?;
        Some(self.files.path(project, &clip.file))
    }

    /// Every model that can write custom scenes, each with whether it can
    /// be used now and what a scene usually costs with it.
    pub fn scene_writer_options(&self) -> Vec<SceneWriterOption> {
        let rates = self.cost_book.rates().ok();
        self.scene_writers()
            .into_iter()
            .map(|(model, ready, on_plan)| {
                let _writing = writing_with(Some(model.clone()));
                let per_scene = rates.as_ref().filter(|_| !on_plan).and_then(|rates| {
                    let calls = writing_calls(CodeKind::Page, None, false, false).usual;
                    let (amount, partial) = self.cost_book.price_at(rates, &calls).ok()?;
                    (!partial).then_some(amount)
                });
                SceneWriterOption {
                    model,
                    ready,
                    per_scene,
                    on_plan,
                }
            })
            .collect()
    }

    /// The most one custom scene costs with the models `text` (*Same as
    /// text*) and `checker` stand for now, for whoever turns proposals on;
    /// `None` when no amount can be said.
    pub fn custom_scene_price(
        &self,
        text: Option<TextModelRef>,
        checker: Option<Checker>,
    ) -> Option<Money> {
        let rates = self.cost_book.rates().ok()?;
        let _writing = crate::text_choice::working_with(text, checker);
        let _scenes = self.claude_route.choice.writing_scenes();
        let calls = writing_calls(CodeKind::Page, None, false, self.scenes_checked_apart()).most;
        let (amount, partial) = self.cost_book.price_at(&rates, &calls).ok()?;
        (!partial && amount > Money::default()).then_some(amount)
    }
}
