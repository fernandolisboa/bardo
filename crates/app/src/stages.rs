//! A video project's stages, from script to publishing (a highlight's,
//! from the highlight on), and where each
//! stands: done, partly done, waiting on the user, open, or locked until
//! an earlier stage gives it something to work on. Every interface style shows the
//! same stages and states; this decides them from the project's views.

use std::time::Duration;

use bardo_domain::Scene;

use bardo_domain::JobState;
pub use bardo_domain::Stage;

use crate::{
    Bardo, DossierStanding, ExportSummary, HighlightStanding, NarrationView, RenderSummary,
    ScenesView, ScriptView, Text,
};

/// Where a stage stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageState {
    Done,
    /// A job of the stage is running.
    Working,
    /// Something waits on the user: a new version to review, or work made
    /// from an older version of an earlier stage.
    Attention,
    /// Partly done.
    Partial,
    /// Nothing done yet, and nothing in the way.
    Open,
    /// Waits on an earlier stage, or is not available yet.
    Locked,
    /// Nothing done, and nothing needed: the video goes on without it
    /// (a video with no dossier). Counts as done for where a video opens.
    Optional,
}

/// The stage's status line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageNote {
    /// The video has no dossier, which it does not need.
    DossierOptional,
    /// Entries a model wrote wait for the user.
    DossierWaiting(usize),
    /// The dossier's confirmed entries.
    DossierEntries(usize),
    /// A research of the dossier is at work (#436).
    DossierResearching,
    /// The highlight is cut, and this long.
    HighlightLength(Duration),
    /// It is being heard or cut.
    HighlightCutting,
    /// Its making failed or was stopped.
    HighlightStopped,
    /// The brief waits for the user to confirm it.
    BriefToConfirm,
    /// Claims the video copied were edited or rejected in the product;
    /// each waits to be kept or dropped.
    BriefClaimsChanged(usize),
    /// A confirmed brief that lost its last claim or its call to action.
    BriefIncomplete,
    /// A confirmed brief and the claims the video uses.
    BriefClaims(usize),
    ScriptMissing,
    /// The brief changed after the script was written.
    ScriptBriefChanged,
    ScriptToReview,
    ScriptWords(usize),
    NarrationMissing,
    NarrationStale,
    NarrationLength(Duration),
    /// A capture's takes, none flagged.
    Takes(usize),
    /// A capture's takes that cannot go to a take model as they are.
    TakesFlagged(usize),
    ScenesMissing,
    ScenesStale,
    /// A version's carried scenes wait to be placed on its narration.
    ScenesToPlace,
    /// Custom scenes wait for their page, those that stopped included
    /// (#741).
    CustomToWrite(usize),
    /// The words the pages of custom scenes wait for changed.
    CustomWords(usize),
    /// Custom scenes with a page wait to be filmed.
    CustomToFilm(usize),
    /// 3D scenes wait for something only the user gives: their ground, a 3D
    /// model, a look at words that changed (#735).
    ThreeDToSetUp(usize),
    /// 3D scenes wait for Blender to draw them.
    ThreeDToDraw(usize),
    ImagesToReview(usize),
    Images {
        done: usize,
        total: usize,
    },
    ClipsToReview(usize),
    Clips {
        done: usize,
        total: usize,
    },
    EditorReady,
    /// The cut can be reviewed and rendered; nothing rendered yet.
    RenderReady,
    /// Files rendered from the cut as it is now.
    Rendered(usize),
    /// Files rendered from an earlier cut or preset.
    RenderOutdated(usize),
    /// Rendered files moved or deleted since (#962), on Render and on
    /// Publish.
    FileGone(usize),
    /// A render job is running.
    Rendering,
    /// The last render failed or was cancelled; it can resume.
    RenderStopped,
    /// Rendered files wait for their metadata and export.
    ExportReady,
    /// Networks exported with their render and metadata as they are now.
    Exported(usize),
    /// Networks exported from an earlier render or metadata.
    ExportOutdated(usize),
    /// An export job is running.
    Exporting,
    /// The last export failed or was cancelled; it can resume.
    ExportStopped,
    Working,
    /// Locked until that stage has something to give.
    After(Stage),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StageStatus {
    pub stage: Stage,
    pub state: StageState,
    pub note: StageNote,
}

impl StageStatus {
    fn new(stage: Stage, state: StageState, note: StageNote) -> Self {
        Self { stage, state, note }
    }

    fn locked(stage: Stage, note: StageNote) -> Self {
        Self::new(stage, StageState::Locked, note)
    }

    fn working(stage: Stage) -> Self {
        Self::new(stage, StageState::Working, StageNote::Working)
    }
}

/// Every stage of a project, in order, from its script, narration, scenes,
/// renders and exports as the projects screen loads them. The Dossier
/// stage is there for every project but an ad, the Brief stage only for an
/// ad project, and the Capture stage only while the narration is a
/// capture's.
pub fn project_stages(
    script: &ScriptView,
    narration: &NarrationView,
    scenes: &ScenesView,
    renders: &RenderSummary,
    exports: &ExportSummary,
) -> Vec<StageStatus> {
    let running = |job: Option<&bardo_domain::Job>| job.is_some_and(|job| job.state().is_active());

    let dossier_stage = script.dossier.map(|dossier| match dossier {
        DossierStanding::None => StageStatus::new(
            Stage::Dossier,
            StageState::Optional,
            StageNote::DossierOptional,
        ),
        DossierStanding::Started {
            researching: true, ..
        } => StageStatus::new(
            Stage::Dossier,
            StageState::Working,
            StageNote::DossierResearching,
        ),
        DossierStanding::Started { waiting, .. } if waiting > 0 => StageStatus::new(
            Stage::Dossier,
            StageState::Attention,
            StageNote::DossierWaiting(waiting),
        ),
        DossierStanding::Started { confirmed, .. } => StageStatus::new(
            Stage::Dossier,
            StageState::Done,
            StageNote::DossierEntries(confirmed),
        ),
    });

    let brief_stage = script.brief.map(|brief| {
        if brief.to_decide > 0 {
            StageStatus::new(
                Stage::Brief,
                StageState::Attention,
                StageNote::BriefClaimsChanged(brief.to_decide),
            )
        } else if !brief.confirmed {
            StageStatus::new(Stage::Brief, StageState::Open, StageNote::BriefToConfirm)
        } else if !brief.ready {
            StageStatus::new(
                Stage::Brief,
                StageState::Attention,
                StageNote::BriefIncomplete,
            )
        } else {
            StageStatus::new(
                Stage::Brief,
                StageState::Done,
                StageNote::BriefClaims(brief.claims),
            )
        }
    });

    let script_stage = if script.brief.is_some_and(|brief| !brief.confirmed) {
        StageStatus::locked(Stage::Script, StageNote::After(Stage::Brief))
    } else if running(script.job.as_ref()) {
        StageStatus::working(Stage::Script)
    } else {
        match &script.script {
            None => StageStatus::new(Stage::Script, StageState::Open, StageNote::ScriptMissing),
            Some(script) if script.pending().is_some() => StageStatus::new(
                Stage::Script,
                StageState::Attention,
                StageNote::ScriptToReview,
            ),
            Some(_) if script.brief.is_some_and(|brief| brief.script_outdated) => StageStatus::new(
                Stage::Script,
                StageState::Attention,
                StageNote::ScriptBriefChanged,
            ),
            Some(script) => StageStatus::new(
                Stage::Script,
                StageState::Done,
                StageNote::ScriptWords(script.text().word_count()),
            ),
        }
    };

    let narration_stage = if narration.script.is_none() {
        StageStatus::locked(Stage::Narration, StageNote::After(Stage::Script))
    } else if running(narration.job.as_ref()) {
        StageStatus::working(Stage::Narration)
    } else {
        match &narration.narration {
            None => StageStatus::new(
                Stage::Narration,
                StageState::Open,
                StageNote::NarrationMissing,
            ),
            Some(_) if narration.stale => StageStatus::new(
                Stage::Narration,
                StageState::Attention,
                StageNote::NarrationStale,
            ),
            Some(recorded) => StageStatus::new(
                Stage::Narration,
                StageState::Done,
                StageNote::NarrationLength(recorded.duration),
            ),
        }
    };

    let capture_stage = narration.capture.as_ref().map(|capture| {
        // A take to fix, or one with more than one face in frame.
        let flagged = capture
            .takes
            .as_slice()
            .iter()
            .enumerate()
            .filter(|(index, take)| {
                take.flag().is_some()
                    || narration
                        .analyses
                        .get(*index)
                        .is_some_and(crate::TakeAnalysisView::blocked)
            })
            .count();
        if narration.stale {
            StageStatus::new(
                Stage::Capture,
                StageState::Attention,
                StageNote::NarrationStale,
            )
        } else if flagged > 0 {
            StageStatus::new(
                Stage::Capture,
                StageState::Attention,
                StageNote::TakesFlagged(flagged),
            )
        } else {
            StageStatus::new(
                Stage::Capture,
                StageState::Done,
                StageNote::Takes(capture.takes.len()),
            )
        }
    });

    let plan = scenes.plan.as_ref();
    let scene_list = plan.map_or(&[][..], |plan| plan.scenes());
    let total = scene_list.len();
    let count = |test: fn(&Scene) -> bool| scene_list.iter().filter(|s| test(s)).count();

    let scenes_stage = if scenes.narration.is_none() {
        StageStatus::locked(Stage::Scenes, StageNote::After(Stage::Narration))
    } else if scenes.is_busy() {
        StageStatus::working(Stage::Scenes)
    } else if plan.is_none() {
        StageStatus::new(Stage::Scenes, StageState::Open, StageNote::ScenesMissing)
    } else if scenes
        .version
        .as_ref()
        .is_some_and(|version| version.can_place)
    {
        StageStatus::new(
            Stage::Scenes,
            StageState::Attention,
            StageNote::ScenesToPlace,
        )
    } else if scenes.stale {
        StageStatus::new(Stage::Scenes, StageState::Attention, StageNote::ScenesStale)
    } else {
        // A scene Bardo composes from a product image (#278) shows that
        // picture, whatever drawing it still holds, once it is composed
        // for the video's shape.
        let to_review = count(|scene| scene.pending().is_some() && !scene.is_undrawn());
        let drawn = scene_list
            .iter()
            .enumerate()
            .filter(|(index, scene)| {
                // Found footage (#444) has no still, and needs none; a
                // composed scene (#472) is a clip, done once it is composed.
                (scene.picture().is_some()
                    || scene.is_found()
                    || (scene.is_composed_scene() && !scenes.to_compose.contains(index))
                    // A custom and a 3D scene have notes of their own, below.
                    || scene.is_custom_scene()
                    || scene.is_three_d_scene())
                    && !scenes.missing_shots.contains(index)
            })
            .count();
        let custom = scenes.custom.holds();
        let three_d = scenes.three_d.holds();
        let scripts = three_d.to_write + three_d.stopped;
        let to_write = custom.to_write + custom.stopped + scripts;
        let to_film = custom.to_film + custom.not_filmed;
        // Names are written by themselves: with no job at it, that failed.
        let naming = (scenes.three_d.naming.as_ref()).is_some_and(|job| job.state().is_active());
        let to_set_up =
            three_d.to_set_up + three_d.words_changed + if naming { 0 } else { three_d.to_name };
        let in_3d = three_d.to_draw + three_d.not_drawn;
        // Every scene that waits is the jobs'; one whose script came from
        // elsewhere is the user's.
        let drawing = three_d.all() > to_set_up + scripts
            && scenes.three_d.to_draw.is_empty()
            && scenes.three_d.to_ask() == 0;
        let waits = |note| StageStatus::new(Stage::Scenes, StageState::Attention, note);
        // Written before the rest is drawn: a page that does not come out
        // right leaves a scene to draw.
        if to_write > 0 {
            let started = scene_list.iter().any(|scene| scene.picture().is_some());
            let state = match started {
                true => StageState::Partial,
                false => StageState::Open,
            };
            StageStatus::new(Stage::Scenes, state, StageNote::CustomToWrite(to_write))
        } else if to_review > 0 {
            waits(StageNote::ImagesToReview(to_review))
        } else if drawn == total && custom.words_changed > 0 {
            waits(StageNote::CustomWords(custom.words_changed))
        } else if drawn == total && to_film > 0 {
            waits(StageNote::CustomToFilm(to_film))
        } else if drawn == total && to_set_up > 0 {
            waits(StageNote::ThreeDToSetUp(to_set_up))
        } else if drawn == total && drawing {
            StageStatus::working(Stage::Scenes)
        } else if drawn == total && in_3d > 0 {
            waits(StageNote::ThreeDToDraw(in_3d))
        } else {
            let state = if drawn == total {
                StageState::Done
            } else {
                StageState::Partial
            };
            StageStatus::new(
                Stage::Scenes,
                state,
                StageNote::Images { done: drawn, total },
            )
        }
    };

    let clips_stage = if !scene_list.iter().any(Scene::can_animate) {
        StageStatus::locked(Stage::Clips, StageNote::After(Stage::Scenes))
    } else if scenes.clips.scenes.iter().any(|clip| clip.is_busy()) {
        StageStatus::working(Stage::Clips)
    } else {
        // A composed scene is never animated: it is owed no clip, and one
        // it still holds from before is not shown.
        let to_review = count(|scene| scene.pending_clip().is_some() && !scene.is_undrawn());
        let animated = count(|scene| scene.clip().is_some() && !scene.is_undrawn());
        // Scenes the production mode leaves still are not owed a clip.
        let mode = scenes.clips.mode;
        let total = scene_list
            .iter()
            .filter(|scene| {
                !scene.is_undrawn() && (mode.animates(scene.start) || scene.clip().is_some())
            })
            .count();
        if to_review > 0 {
            StageStatus::new(
                Stage::Clips,
                StageState::Attention,
                StageNote::ClipsToReview(to_review),
            )
        } else {
            let state = match animated {
                done if done == total => StageState::Done,
                0 => StageState::Open,
                _ => StageState::Partial,
            };
            StageStatus::new(
                Stage::Clips,
                state,
                StageNote::Clips {
                    done: animated,
                    total,
                },
            )
        }
    };

    // The rough cut is built from the planned scenes over the narration.
    let edit_stage = if plan.is_none() {
        StageStatus::locked(Stage::Edit, StageNote::After(Stage::Scenes))
    } else {
        StageStatus::new(Stage::Edit, StageState::Open, StageNote::EditorReady)
    };

    dossier_stage
        .into_iter()
        .chain(brief_stage)
        .chain([script_stage, narration_stage])
        .chain(capture_stage)
        .chain([
            scenes_stage,
            clips_stage,
            edit_stage,
            render_stage(renders),
            publish_stage(exports),
        ])
        .collect()
}

/// The Render stage, of any video.
fn render_stage(renders: &RenderSummary) -> StageStatus {
    let render_job = renders.job.as_ref().map(|job| job.state());
    if !renders.has_cut {
        StageStatus::locked(Stage::Render, StageNote::After(Stage::Edit))
    } else if render_job.is_some_and(JobState::is_active) {
        StageStatus::new(Stage::Render, StageState::Working, StageNote::Rendering)
    } else if matches!(render_job, Some(JobState::Failed | JobState::Cancelled)) {
        StageStatus::new(
            Stage::Render,
            StageState::Attention,
            StageNote::RenderStopped,
        )
    } else if renders.gone > 0 {
        StageStatus::new(
            Stage::Render,
            StageState::Attention,
            StageNote::FileGone(renders.gone),
        )
    } else if renders.outdated > 0 {
        StageStatus::new(
            Stage::Render,
            StageState::Attention,
            StageNote::RenderOutdated(renders.outdated),
        )
    } else if renders.current > 0 {
        StageStatus::new(
            Stage::Render,
            StageState::Done,
            StageNote::Rendered(renders.current),
        )
    } else {
        StageStatus::new(Stage::Render, StageState::Open, StageNote::RenderReady)
    }
}

/// Whether Publish opens: it waits for a file of the video.
pub(crate) fn publish_opens(exports: &ExportSummary) -> bool {
    exports.rendered > 0
}

/// The Publish stage, of any video.
fn publish_stage(exports: &ExportSummary) -> StageStatus {
    let export_job = exports.job.as_ref().map(|job| job.state());
    if !publish_opens(exports) {
        StageStatus::locked(Stage::Publish, StageNote::After(Stage::Render))
    } else if export_job.is_some_and(JobState::is_active) {
        StageStatus::new(Stage::Publish, StageState::Working, StageNote::Exporting)
    } else if matches!(export_job, Some(JobState::Failed | JobState::Cancelled)) {
        StageStatus::new(
            Stage::Publish,
            StageState::Attention,
            StageNote::ExportStopped,
        )
    } else if exports.gone > 0 {
        StageStatus::new(
            Stage::Publish,
            StageState::Attention,
            StageNote::FileGone(exports.gone),
        )
    } else if exports.outdated > 0 {
        StageStatus::new(
            Stage::Publish,
            StageState::Attention,
            StageNote::ExportOutdated(exports.outdated),
        )
    } else if exports.exported > 0 {
        let state = if exports.exported == exports.rendered {
            StageState::Done
        } else {
            StageState::Partial
        };
        StageStatus::new(Stage::Publish, state, StageNote::Exported(exports.exported))
    } else if exports.to_render > 0 {
        // No file left to post is of the video as it is now.
        StageStatus::new(
            Stage::Publish,
            StageState::Attention,
            StageNote::RenderOutdated(exports.to_render),
        )
    } else {
        StageStatus::new(Stage::Publish, StageState::Open, StageNote::ExportReady)
    }
}

/// Every stage of a highlight's video (#709), in order: the highlight, and
/// from there on what every video goes through. It has no script,
/// narration or scenes: its people speak for themselves.
pub fn highlight_stages(
    highlight: HighlightStanding,
    renders: &RenderSummary,
    exports: &ExportSummary,
) -> Vec<StageStatus> {
    let (state, note) = match highlight {
        HighlightStanding::Cut(length) => (StageState::Done, StageNote::HighlightLength(length)),
        HighlightStanding::Working => (StageState::Working, StageNote::HighlightCutting),
        HighlightStanding::Stopped => (StageState::Attention, StageNote::HighlightStopped),
    };
    let edit = if matches!(highlight, HighlightStanding::Cut(_)) {
        StageStatus::new(Stage::Edit, StageState::Open, StageNote::EditorReady)
    } else {
        StageStatus::locked(Stage::Edit, StageNote::After(Stage::Highlight))
    };
    vec![
        StageStatus::new(Stage::Highlight, state, note),
        edit,
        render_stage(renders),
        publish_stage(exports),
    ]
}

impl StageNote {
    /// Whether the step a stage waits on says the same as its note ("2
    /// waiting", "review the 2 waiting entries"). A note that counts what
    /// is done, or says what made the stage out of date, says more.
    pub fn told_by_its_step(self) -> bool {
        matches!(
            self,
            StageNote::DossierWaiting(_)
                | StageNote::BriefToConfirm
                | StageNote::BriefClaimsChanged(_)
                | StageNote::BriefIncomplete
                | StageNote::ScriptMissing
                | StageNote::ScriptToReview
                | StageNote::NarrationMissing
                | StageNote::TakesFlagged(_)
                | StageNote::ScenesMissing
                | StageNote::ScenesToPlace
                | StageNote::CustomToWrite(_)
                | StageNote::CustomToFilm(_)
                | StageNote::ThreeDToSetUp(_)
                | StageNote::ThreeDToDraw(_)
                | StageNote::ImagesToReview(_)
                | StageNote::ClipsToReview(_)
                | StageNote::RenderReady
                | StageNote::ExportReady
        )
    }
}

impl Bardo {
    /// A stage's status line in the interface language.
    pub fn stage_note(&self, note: StageNote) -> String {
        let n = |text: Text, n: usize| self.text_with(text, &[("n", &n.to_string())]);
        let of = |text: Text, done: usize, total: usize| {
            self.text_with(
                text,
                &[("done", &done.to_string()), ("total", &total.to_string())],
            )
        };
        match note {
            StageNote::DossierOptional => self.text(Text::StageDossierOptional).into_owned(),
            StageNote::DossierWaiting(waiting) => n(Text::StageDossierWaiting, waiting),
            StageNote::DossierEntries(1) => self.text(Text::StageDossierEntry).into_owned(),
            StageNote::DossierEntries(entries) => n(Text::StageDossierEntries, entries),
            StageNote::DossierResearching => self.text(Text::StageDossierResearching).into_owned(),
            StageNote::BriefToConfirm => self.text(Text::StageBriefToConfirm).into_owned(),
            StageNote::BriefClaimsChanged(1) => {
                self.text(Text::StageBriefClaimChanged).into_owned()
            }
            StageNote::BriefClaimsChanged(claims) => n(Text::StageBriefClaimsChanged, claims),
            StageNote::BriefIncomplete => self.text(Text::StageBriefIncomplete).into_owned(),
            StageNote::BriefClaims(1) => self.text(Text::StageBriefClaim).into_owned(),
            StageNote::BriefClaims(claims) => n(Text::StageBriefClaims, claims),
            StageNote::ScriptBriefChanged => self.text(Text::StageScriptBriefChanged).into_owned(),
            StageNote::ScriptMissing => self.text(Text::StageScriptMissing).into_owned(),
            StageNote::ScriptToReview => self.text(Text::StageScriptToReview).into_owned(),
            StageNote::ScriptWords(words) => n(Text::StageScriptWords, words),
            StageNote::NarrationMissing => self.text(Text::StageNarrationMissing).into_owned(),
            StageNote::NarrationStale => self.text(Text::StageNarrationStale).into_owned(),
            StageNote::HighlightCutting => self.text(Text::StageHighlightCutting).into_owned(),
            StageNote::HighlightStopped => self.text(Text::StageHighlightStopped).into_owned(),
            StageNote::NarrationLength(length) | StageNote::HighlightLength(length) => {
                let seconds = length.as_secs();
                format!("{}:{:02}", seconds / 60, seconds % 60)
            }
            StageNote::Takes(1) => self.text(Text::StageTakesOne).into_owned(),
            StageNote::Takes(takes) => n(Text::StageTakes, takes),
            StageNote::TakesFlagged(takes) => n(Text::StageTakesFlagged, takes),
            StageNote::ScenesMissing => self.text(Text::StageScenesMissing).into_owned(),
            StageNote::ScenesStale => self.text(Text::StageScenesStale).into_owned(),
            StageNote::ScenesToPlace => self.text(Text::StageScenesToPlace).into_owned(),
            StageNote::CustomToWrite(1) => self.text(Text::StageCustomToWriteOne).into_owned(),
            StageNote::CustomToWrite(count) => n(Text::StageCustomToWrite, count),
            StageNote::CustomWords(1) => self.text(Text::StageCustomWordsOne).into_owned(),
            StageNote::CustomWords(count) => n(Text::StageCustomWords, count),
            StageNote::CustomToFilm(1) => self.text(Text::StageCustomToFilmOne).into_owned(),
            StageNote::CustomToFilm(count) => n(Text::StageCustomToFilm, count),
            StageNote::ThreeDToSetUp(count) => n(
                Text::counted(count, Text::StageThreeDToSetUpOne, Text::StageThreeDToSetUp),
                count,
            ),
            StageNote::ThreeDToDraw(count) => n(
                Text::counted(count, Text::StageThreeDToDrawOne, Text::StageThreeDToDraw),
                count,
            ),
            StageNote::ImagesToReview(count) | StageNote::ClipsToReview(count) => {
                n(Text::StageToReview, count)
            }
            StageNote::Images { done, total } => of(
                Text::counted(total, Text::StageImagesOne, Text::StageImages),
                done,
                total,
            ),
            StageNote::Clips { total: 0, .. } => self.text(Text::StageClipsNone).into_owned(),
            StageNote::Clips { done, total } => of(
                Text::counted(total, Text::StageClipsOne, Text::StageClips),
                done,
                total,
            ),
            StageNote::EditorReady => self.text(Text::StageEditorReady).into_owned(),
            StageNote::RenderReady => self.text(Text::StageRenderReady).into_owned(),
            StageNote::Rendered(files) => n(Text::StageRendered, files),
            StageNote::RenderOutdated(files) => n(Text::StageRenderOutdated, files),
            StageNote::FileGone(files) => n(Text::StageFileGone, files),
            StageNote::Rendering => self.text(Text::StageRendering).into_owned(),
            StageNote::RenderStopped => self.text(Text::StageRenderStopped).into_owned(),
            StageNote::ExportReady => self.text(Text::StageExportReady).into_owned(),
            StageNote::Exported(networks) => n(Text::StageExported, networks),
            StageNote::ExportOutdated(networks) => n(Text::StageExportOutdated, networks),
            StageNote::Exporting => self.text(Text::StageExporting).into_owned(),
            StageNote::ExportStopped => self.text(Text::StageExportStopped).into_owned(),
            StageNote::Working => self.text(Text::StageWorking).into_owned(),
            StageNote::After(stage) => self.text(Text::StageAfter(stage)).into_owned(),
        }
    }
}

/// The stage a project opens on: the first page stage with work left,
/// else the last one that can be opened. An optional stage counts as done.
pub fn opening_stage(stages: &[StageStatus]) -> Stage {
    let pages = || stages.iter().filter(|status| status.stage.is_page());
    pages()
        .find(|status| {
            !matches!(
                status.state,
                StageState::Done | StageState::Locked | StageState::Optional
            )
        })
        .or_else(|| {
            pages()
                .rev()
                .find(|status| status.state != StageState::Locked)
        })
        .map_or(Stage::Script, |status| status.stage)
}

/// Where one scene stands at the Scenes or Clips stage: what its card
/// says, and whether the "Pending" filter keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneState {
    Done,
    /// Has no image yet.
    ToDraw,
    /// Has an image and no clip yet.
    ToAnimate,
    /// Its clip is being made.
    Animating,
    /// Its clip is being drawn in 3D, or waits its turn (#735).
    Drawing,
    /// A new image or clip waits for the user to keep it or not.
    Review,
    /// Its last image or clip failed.
    Failed,
    /// It shows the product in use, and the product in its picture or
    /// clip waits for the user's check (#279).
    CheckProduct,
}

impl SceneState {
    /// Whether the scene still needs something at that stage.
    pub fn is_pending(self) -> bool {
        self != SceneState::Done
    }
}

/// The scene a stage opens on (#968): the first with something new to
/// decide on, else the first with something left, else the first.
pub fn waiting_scene(states: &[SceneState]) -> Option<usize> {
    let first = |waits: fn(&SceneState) -> bool| states.iter().position(waits);
    first(|state| *state == SceneState::Review)
        .or_else(|| first(|state| state.is_pending()))
        .or((!states.is_empty()).then_some(0))
}

/// Every planned scene's state at `stage` (Scenes or Clips), in order;
/// empty without a plan.
pub fn scene_states(scenes: &ScenesView, stage: Stage) -> Vec<SceneState> {
    let Some(plan) = &scenes.plan else {
        return Vec::new();
    };
    plan.scenes()
        .iter()
        .enumerate()
        .map(|(index, scene)| {
            // A scene Bardo composes (#278) is done once it has its
            // picture in the video's shape, at either stage: it is never
            // drawn or animated. So is a found one (#444), at once.
            if scene.is_found() {
                return SceneState::Done;
            }
            // A composed scene (#472) is done once its clip is made for
            // what it holds now, at either stage; until then it waits, as
            // a composed picture does.
            if scene.is_composed_scene() {
                return if !scenes.to_compose.contains(&index) {
                    SceneState::Done
                } else if scene.failure().is_some() && stage != Stage::Clips {
                    SceneState::Failed
                } else {
                    SceneState::ToDraw
                };
            }
            // So is a custom one (#741), once its page has a clip; a newer
            // version waits for its review at the Scenes stage.
            if let Some(custom) = scenes.custom.scene(index) {
                return match (custom.hold, custom.state) {
                    (Some(crate::CustomHold::NotFilmed), _) if stage != Stage::Clips => {
                        SceneState::Failed
                    }
                    (Some(_), _) => SceneState::ToDraw,
                    (None, bardo_domain::CustomState::Review) if stage != Stage::Clips => {
                        SceneState::Review
                    }
                    _ => SceneState::Done,
                };
            }
            // And a 3D one (#735), once its clip is up to date.
            if let Some(three_d) = scenes.three_d.scene(index) {
                let at_work = matches!(
                    three_d.work,
                    Some(crate::ThreeDWork::Draws { .. } | crate::ThreeDWork::Waits)
                );
                return match three_d.hold {
                    Some(_) if at_work => SceneState::Drawing,
                    Some(crate::ThreeDHold::NotDrawn) if stage != Stage::Clips => {
                        SceneState::Failed
                    }
                    Some(_) => SceneState::ToDraw,
                    None if three_d.state == bardo_domain::ThreeDState::Review
                        && stage != Stage::Clips =>
                    {
                        SceneState::Review
                    }
                    None => SceneState::Done,
                };
            }
            if scene.shows_composed_shot() {
                let composed = scene.picture().is_some() && !scenes.missing_shots.contains(&index);
                return if composed {
                    SceneState::Done
                } else if scene.failure().is_some() && stage != Stage::Clips {
                    SceneState::Failed
                } else {
                    SceneState::ToDraw
                };
            }
            if stage == Stage::Clips {
                let busy = scenes
                    .clips
                    .scenes
                    .get(index)
                    .is_some_and(|clip| clip.is_busy());
                if busy {
                    SceneState::Animating
                } else if scene.pending_clip().is_some() {
                    SceneState::Review
                } else if scene.clip_failure().is_some() {
                    SceneState::Failed
                } else if !scene.product_checked()
                    || (scene.clip().is_some() && !scene.clip_checked())
                {
                    // The product in use: its picture is checked before it
                    // is animated, and its clip before the cut plays it.
                    if scene.product_drawn() {
                        SceneState::CheckProduct
                    } else {
                        SceneState::ToDraw
                    }
                } else if scene.clip().is_none() && !scenes.clips.mode.animates(scene.start) {
                    // The production mode keeps it a still image.
                    SceneState::Done
                } else if !scene.can_animate() {
                    SceneState::ToDraw
                } else if scene.clip().is_none() {
                    SceneState::ToAnimate
                } else {
                    SceneState::Done
                }
            } else if scene.pending().is_some() {
                SceneState::Review
            } else if scene.failure().is_some() {
                SceneState::Failed
            } else if scene.image().is_none()
                || (scene.shows_product_in_use() && !scene.product_drawn())
            {
                SceneState::ToDraw
            } else if scene.needs_product_check() {
                SceneState::CheckProduct
            } else {
                SceneState::Done
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use bardo_domain::{Job, JobKind, ProfileId, VideoProject};

    use super::*;
    use crate::scenes::tests::{Harness, done, project};
    use crate::{Bardo, BudgetConsent};

    fn stages(app: &Bardo, project: &VideoProject) -> Vec<StageStatus> {
        project_stages(
            &app.script(project.id).unwrap(),
            &app.narration(project.id).unwrap(),
            &app.scenes(project.id).unwrap(),
            &app.render_summary(project.id).unwrap(),
            &app.export_summary(project.id).unwrap(),
        )
    }

    fn of(stages: &[StageStatus], stage: Stage) -> (StageState, StageNote) {
        let status = stages.iter().find(|s| s.stage == stage).unwrap();
        (status.state, status.note)
    }

    #[test]
    fn a_new_project_starts_at_its_script_with_the_rest_locked_and_saying_why() {
        let h = Harness::new();
        let app = h.start();
        let stages = stages(&app, &project(&app));

        // The Highlight stage shows only for a highlight, the Brief stage
        // for an ad, and the Capture stage with a capture.
        assert_eq!(
            stages.iter().map(|s| s.stage).collect::<Vec<_>>(),
            Stage::ALL
                .into_iter()
                .filter(|stage| !matches!(stage, Stage::Highlight | Stage::Brief | Stage::Capture))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            of(&stages, Stage::Script),
            (StageState::Open, StageNote::ScriptMissing)
        );
        assert_eq!(
            of(&stages, Stage::Narration),
            (StageState::Locked, StageNote::After(Stage::Script))
        );
        assert_eq!(
            of(&stages, Stage::Scenes),
            (StageState::Locked, StageNote::After(Stage::Narration))
        );
        for stage in [Stage::Clips, Stage::Edit] {
            assert_eq!(
                of(&stages, stage),
                (StageState::Locked, StageNote::After(Stage::Scenes)),
                "{stage:?}"
            );
        }
        assert_eq!(
            of(&stages, Stage::Render),
            (StageState::Locked, StageNote::After(Stage::Edit))
        );
        assert_eq!(
            of(&stages, Stage::Publish),
            (StageState::Locked, StageNote::After(Stage::Render))
        );
        assert_eq!(opening_stage(&stages), Stage::Script);
    }

    #[test]
    fn a_note_its_step_repeats_is_told_from_one_that_says_more() {
        for told in [
            StageNote::DossierWaiting(2),
            StageNote::ScriptMissing,
            StageNote::ScenesMissing,
        ] {
            assert!(told.told_by_its_step(), "{told:?}");
        }
        for more in [
            StageNote::ScriptWords(900),
            StageNote::After(Stage::Script),
            StageNote::NarrationLength(std::time::Duration::from_secs(60)),
        ] {
            assert!(!more.told_by_its_step(), "{more:?}");
        }
    }

    #[test]
    fn a_narrated_project_opens_on_its_scenes() {
        let h = Harness::new();
        let app = h.start();
        let project = h.narrated_project(&app);
        let stages = stages(&app, &project);

        let words = app
            .script(project.id)
            .unwrap()
            .script
            .unwrap()
            .text()
            .word_count();
        assert_eq!(
            of(&stages, Stage::Script),
            (StageState::Done, StageNote::ScriptWords(words))
        );
        let length = app
            .narration(project.id)
            .unwrap()
            .narration
            .unwrap()
            .duration;
        assert_eq!(
            of(&stages, Stage::Narration),
            (StageState::Done, StageNote::NarrationLength(length))
        );
        assert_eq!(
            of(&stages, Stage::Scenes),
            (StageState::Open, StageNote::ScenesMissing)
        );
        assert_eq!(opening_stage(&stages), Stage::Scenes);
    }

    #[test]
    fn planned_scenes_count_their_images_and_open_the_editor() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.planned_project(&app);
        let stages = stages(&app, &project);

        assert_eq!(
            of(&stages, Stage::Scenes),
            (StageState::Partial, StageNote::Images { done: 0, total: 3 })
        );
        assert_eq!(
            of(&stages, Stage::Clips),
            (StageState::Locked, StageNote::After(Stage::Scenes)),
            "a clip starts from an image"
        );
        assert_eq!(
            of(&stages, Stage::Edit),
            (StageState::Open, StageNote::EditorReady)
        );
        assert_eq!(
            of(&stages, Stage::Render),
            (StageState::Open, StageNote::RenderReady)
        );
        assert_eq!(opening_stage(&stages), Stage::Scenes);
    }

    #[test]
    fn drawn_scenes_hand_over_to_clips_and_new_versions_wait_for_review() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let drawn = stages(&app, &project);
        assert_eq!(
            of(&drawn, Stage::Scenes),
            (StageState::Done, StageNote::Images { done: 3, total: 3 })
        );
        assert_eq!(
            of(&drawn, Stage::Clips),
            (StageState::Open, StageNote::Clips { done: 0, total: 3 })
        );
        assert_eq!(opening_stage(&drawn), Stage::Clips);

        done(
            &app,
            app.regenerate_scene_image(project.id, 1, BudgetConsent::Ask)
                .unwrap(),
        );
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        let review = stages(&app, &project);
        assert_eq!(
            of(&review, Stage::Scenes),
            (StageState::Attention, StageNote::ImagesToReview(1))
        );
        assert_eq!(
            of(&review, Stage::Clips),
            (StageState::Attention, StageNote::ClipsToReview(1))
        );
        assert_eq!(opening_stage(&review), Stage::Scenes);

        app.accept_scene_image(project.id, 1).unwrap();
        app.accept_scene_clip(project.id, 0).unwrap();
        let accepted = stages(&app, &project);
        assert_eq!(of(&accepted, Stage::Scenes).0, StageState::Done);
        assert_eq!(
            of(&accepted, Stage::Clips),
            (StageState::Partial, StageNote::Clips { done: 1, total: 3 })
        );
    }

    #[test]
    fn scenes_the_mode_keeps_still_are_not_owed_a_clip() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        app.set_project_production(project.id, Some(bardo_domain::ProductionMode::Economy))
            .unwrap();
        assert_eq!(
            of(&stages(&app, &project), Stage::Clips),
            (StageState::Done, StageNote::Clips { done: 0, total: 0 })
        );
        let view = app.scenes(project.id).unwrap();
        assert_eq!(scene_states(&view, Stage::Clips), vec![SceneState::Done; 3]);
    }

    #[test]
    fn an_edited_script_puts_its_narration_out_of_date() {
        let h = Harness::new();
        let app = h.start();
        let project = h.narrated_project(&app);
        app.edit_script(project.id, "A different script, read again.")
            .unwrap();
        let stages = stages(&app, &project);
        assert_eq!(
            of(&stages, Stage::Narration),
            (StageState::Attention, StageNote::NarrationStale)
        );
        assert_eq!(opening_stage(&stages), Stage::Narration);
    }

    #[test]
    fn status_lines_read_in_the_interface_language() {
        let h = Harness::new();
        let app = h.start();
        assert_eq!(
            app.stage_note(StageNote::Images { done: 4, total: 6 }),
            "4 of 6 images"
        );
        assert_eq!(
            app.stage_note(StageNote::NarrationLength(Duration::from_secs(96))),
            "1:36"
        );
        assert_eq!(
            app.stage_note(StageNote::After(Stage::Scenes)),
            "After the scenes"
        );
        assert_eq!(
            app.stage_note(StageNote::Clips { done: 0, total: 0 }),
            "Still images only"
        );
    }

    #[test]
    fn each_scene_says_what_it_still_needs_at_its_stage() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.planned_project(&app);
        let planned = app.scenes(project.id).unwrap();
        assert_eq!(
            scene_states(&planned, Stage::Scenes),
            vec![SceneState::ToDraw; 3]
        );
        assert_eq!(
            scene_states(&planned, Stage::Clips),
            vec![SceneState::ToDraw; 3],
            "a clip starts from an image"
        );

        let (project, _) = h.drawn_project(&app);
        done(
            &app,
            app.regenerate_scene_image(project.id, 1, BudgetConsent::Ask)
                .unwrap(),
        );
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        let view = app.scenes(project.id).unwrap();
        assert_eq!(
            scene_states(&view, Stage::Scenes),
            vec![SceneState::Done, SceneState::Review, SceneState::Done]
        );
        let clips = scene_states(&view, Stage::Clips);
        assert_eq!(
            clips,
            vec![
                SceneState::Review,
                SceneState::ToAnimate,
                SceneState::ToAnimate
            ]
        );
        assert_eq!(clips.iter().filter(|s| s.is_pending()).count(), 3);
        assert!(!SceneState::Done.is_pending());
    }

    #[test]
    fn with_every_page_done_the_project_opens_on_its_last_page() {
        let done = |stage| StageStatus::new(stage, StageState::Done, StageNote::Working);
        let mut stages: Vec<_> = Stage::ALL.into_iter().map(done).collect();
        assert_eq!(opening_stage(&stages), Stage::Publish);
        let mut lock = |stage, after| {
            let at = stages.iter().position(|status| status.stage == stage);
            stages[at.unwrap()] = StageStatus::locked(stage, StageNote::After(after));
            opening_stage(&stages)
        };
        assert_eq!(lock(Stage::Publish, Stage::Render), Stage::Render);
        assert_eq!(lock(Stage::Render, Stage::Edit), Stage::Clips);
    }

    #[test]
    fn a_highlight_has_four_stages_and_edits_once_it_is_cut() {
        let stages = |standing, renders: &RenderSummary| {
            highlight_stages(standing, renders, &ExportSummary::default())
        };
        let none = RenderSummary::default();
        let length = Duration::from_secs(42);
        let cut = stages(HighlightStanding::Cut(length), &none);
        let order: Vec<Stage> = cut.iter().map(|status| status.stage).collect();
        assert_eq!(
            order,
            [Stage::Highlight, Stage::Edit, Stage::Render, Stage::Publish]
        );
        assert_eq!(
            of(&cut, Stage::Highlight),
            (StageState::Done, StageNote::HighlightLength(length))
        );
        assert_eq!(of(&cut, Stage::Edit).0, StageState::Open);
        for (standing, state) in [
            (HighlightStanding::Working, StageState::Working),
            (HighlightStanding::Stopped, StageState::Attention),
        ] {
            let stages = stages(standing, &none);
            assert_eq!(of(&stages, Stage::Highlight).0, state);
            assert_eq!(of(&stages, Stage::Edit).0, StageState::Locked);
            assert_eq!(opening_stage(&stages), Stage::Highlight);
        }
    }

    /// The Render stage of a project with a cut, from its summary.
    fn render_stage(summary: RenderSummary) -> (StageState, StageNote) {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.planned_project(&app);
        let stages = project_stages(
            &app.script(project.id).unwrap(),
            &app.narration(project.id).unwrap(),
            &app.scenes(project.id).unwrap(),
            &RenderSummary {
                has_cut: true,
                ..summary
            },
            &ExportSummary::default(),
        );
        of(&stages, Stage::Render)
    }

    #[test]
    fn the_render_stage_follows_its_files_and_its_last_job() {
        let job = |state: Option<JobState>| {
            let mut job = Job::new(ProfileId::new(), JobKind::Render, "{}");
            match state {
                Some(JobState::Cancelled) => job.cancel().unwrap(),
                Some(JobState::Done) => {
                    job.start(SystemTime::now()).unwrap();
                    job.complete().unwrap();
                }
                _ => {}
            }
            Some(job)
        };
        assert_eq!(
            render_stage(RenderSummary {
                current: 2,
                ..RenderSummary::default()
            }),
            (StageState::Done, StageNote::Rendered(2))
        );
        assert_eq!(
            render_stage(RenderSummary {
                current: 1,
                outdated: 1,
                job: job(Some(JobState::Done)),
                ..RenderSummary::default()
            }),
            (StageState::Attention, StageNote::RenderOutdated(1))
        );
        assert_eq!(
            render_stage(RenderSummary {
                current: 1,
                outdated: 1,
                gone: 1,
                ..RenderSummary::default()
            }),
            (StageState::Attention, StageNote::FileGone(1))
        );
        assert_eq!(
            render_stage(RenderSummary {
                current: 2,
                job: job(None),
                ..RenderSummary::default()
            }),
            (StageState::Working, StageNote::Rendering)
        );
        assert_eq!(
            render_stage(RenderSummary {
                current: 1,
                job: job(Some(JobState::Cancelled)),
                ..RenderSummary::default()
            }),
            (StageState::Attention, StageNote::RenderStopped)
        );
    }

    /// The Publish stage of a project with a cut, from its summary.
    fn publish_stage(summary: ExportSummary) -> (StageState, StageNote) {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.planned_project(&app);
        let stages = project_stages(
            &app.script(project.id).unwrap(),
            &app.narration(project.id).unwrap(),
            &app.scenes(project.id).unwrap(),
            &RenderSummary {
                has_cut: true,
                current: summary.rendered,
                ..RenderSummary::default()
            },
            &summary,
        );
        of(&stages, Stage::Publish)
    }

    #[test]
    fn the_publish_stage_opens_with_a_render_and_follows_its_exports() {
        let job = |cancelled: bool| {
            let mut job = Job::new(ProfileId::new(), JobKind::Export, "{}");
            if cancelled {
                job.cancel().unwrap();
            }
            Some(job)
        };
        assert_eq!(
            publish_stage(ExportSummary::default()),
            (StageState::Locked, StageNote::After(Stage::Render))
        );
        assert_eq!(
            publish_stage(ExportSummary {
                rendered: 2,
                ..ExportSummary::default()
            }),
            (StageState::Open, StageNote::ExportReady)
        );
        // Every file is of an earlier cut: they are to be rendered again.
        assert_eq!(
            publish_stage(ExportSummary {
                rendered: 2,
                to_render: 2,
                ..ExportSummary::default()
            }),
            (StageState::Attention, StageNote::RenderOutdated(2))
        );
        assert_eq!(
            publish_stage(ExportSummary {
                rendered: 2,
                exported: 1,
                ..ExportSummary::default()
            }),
            (StageState::Partial, StageNote::Exported(1))
        );
        assert_eq!(
            publish_stage(ExportSummary {
                rendered: 2,
                exported: 2,
                ..ExportSummary::default()
            }),
            (StageState::Done, StageNote::Exported(2))
        );
        // Every file gone: it stays open, for the posts that are up.
        assert_eq!(
            publish_stage(ExportSummary {
                rendered: 2,
                gone: 2,
                ..ExportSummary::default()
            }),
            (StageState::Attention, StageNote::FileGone(2))
        );
        assert_eq!(
            publish_stage(ExportSummary {
                rendered: 2,
                exported: 1,
                outdated: 1,
                ..ExportSummary::default()
            }),
            (StageState::Attention, StageNote::ExportOutdated(1))
        );
        assert_eq!(
            publish_stage(ExportSummary {
                rendered: 2,
                job: job(false),
                ..ExportSummary::default()
            }),
            (StageState::Working, StageNote::Exporting)
        );
        assert_eq!(
            publish_stage(ExportSummary {
                rendered: 2,
                exported: 2,
                job: job(true),
                ..ExportSummary::default()
            }),
            (StageState::Attention, StageNote::ExportStopped)
        );
    }
}
