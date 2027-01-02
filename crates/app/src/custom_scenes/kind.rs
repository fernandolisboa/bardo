//! The two kinds of scene whose code a text model writes: a custom scene's
//! page and a written 3D scene's script (#736). Who is asked, what is paid
//! for and when it stops is the same for both; here is what is not.

use std::collections::HashSet;
use std::time::SystemTime;

use bardo_domain::{
    Attempt, ChangeNote, ChangeOf, CodeWriting, CostPurpose, CustomScene, JobKind, Make,
    NoSuchScene, PageVersion, RepositoryError, Scene, ScenePlan, ScenePlanRepository, ThreeDScene,
};

/// A kind of scene code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeKind {
    /// Of a custom scene, filmed by the browser.
    Page,
    /// Of a written 3D scene, drawn by Blender.
    Script,
}

impl CodeKind {
    pub const ALL: [Self; 2] = [Self::Page, Self::Script];

    /// The code `scene` shows, or waits for; `None` for any other scene.
    pub fn of(scene: &Scene) -> Option<Self> {
        if scene.is_custom_scene() {
            return Some(Self::Page);
        }
        let written = scene.is_three_d_scene()
            && (scene.three_d_scene()).is_some_and(|kept| kept.make() == Make::Written);
        written.then_some(Self::Script)
    }

    /// The code a job of `kind` writes.
    pub(crate) fn of_job(kind: JobKind) -> Option<Self> {
        Self::ALL.into_iter().find(|code| code.job() == kind)
    }

    /// The job that writes it.
    pub(crate) fn job(self) -> JobKind {
        match self {
            Self::Page => JobKind::SceneWriting,
            Self::Script => JobKind::ThreeDWriting,
        }
    }

    /// What its calls are paid as.
    pub(crate) fn purpose(self) -> CostPurpose {
        match self {
            Self::Page => CostPurpose::CustomScenes,
            Self::Script => CostPurpose::ThreeDScenes,
        }
    }

    /// Whether `scene` shows code of this kind, or waits for it.
    pub fn is_shown(self, scene: &Scene) -> bool {
        Self::of(scene) == Some(self)
    }

    /// What `scene` keeps of this kind, whatever it shows.
    pub fn record(self, scene: &Scene) -> Option<&CustomScene> {
        match self {
            Self::Page => scene.custom_scene(),
            Self::Script => Some(scene.three_d_scene()?.written()?.record()),
        }
    }

    /// Whether what `scene` keeps was made by a newer Bardo.
    pub(super) fn is_newer(self, scene: &Scene) -> bool {
        match self {
            Self::Page => scene.custom().is_some_and(|kept| kept.scene().is_none()),
            Self::Script => (scene.three_d()).is_some_and(|kept| kept.scene().is_none()),
        }
    }

    /// What scene `index` of `plan` keeps of this kind, to change.
    pub(super) fn held(
        self,
        plan: &mut ScenePlan,
        index: usize,
    ) -> Result<Option<Held<'_>>, NoSuchScene> {
        let scene = plan.scene_mut(index, bardo_domain::now())?;
        Ok(match self {
            Self::Page => scene.custom_scene_mut().map(Held::Page),
            Self::Script => (scene.three_d_scene_mut())
                .filter(|kept| kept.written().is_some())
                .map(Held::Script),
        })
    }

    /// The files scene `index` of `plan` holds for this kind.
    pub(super) fn files(self, plan: &ScenePlan, index: usize) -> HashSet<String> {
        let Some(scene) = plan.scenes().get(index) else {
            return HashSet::new();
        };
        match self {
            Self::Page => (scene.custom_scene().into_iter())
                .flat_map(CustomScene::files)
                .map(str::to_owned)
                .collect(),
            Self::Script => (scene.three_d_scene())
                .map(crate::three_d::files_of)
                .unwrap_or_default(),
        }
    }

    /// Scene `index` goes back to the kind it was before.
    pub(super) fn leave(
        self,
        plan: &mut ScenePlan,
        index: usize,
        now: SystemTime,
    ) -> Result<(), String> {
        match self {
            Self::Page => plan.leave_custom(index, now).map(drop).map_err(said),
            Self::Script => plan.leave_three_d(index, now).map(drop).map_err(said),
        }
    }

    pub(super) fn save(
        self,
        plans: &dyn ScenePlanRepository,
        plan: &ScenePlan,
        index: usize,
    ) -> Result<(), RepositoryError> {
        match self {
            Self::Page => plans.save_custom_scene(plan, index),
            Self::Script => plans.save_three_d_scene(plan, index),
        }
    }
}

fn said(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// What a scene keeps of a kind of code, to change.
pub(super) enum Held<'a> {
    Page(&'a mut CustomScene),
    Script(&'a mut ThreeDScene),
}

/// A script always has where to be: [`CodeKind::held`] looks.
const WRITTEN: &str = "a held script has its written scene";

impl Held<'_> {
    pub(super) fn record(&self) -> &CustomScene {
        match self {
            Self::Page(custom) => custom,
            Self::Script(scene) => scene.written().expect(WRITTEN).record(),
        }
    }

    pub(super) fn write(&mut self) {
        match self {
            Self::Page(custom) => custom.write(),
            Self::Script(scene) => scene.written_mut().expect(WRITTEN).write(),
        }
    }

    pub(super) fn change(&mut self, of: ChangeOf, note: &ChangeNote) -> Option<()> {
        match self {
            Self::Page(custom) => custom.change(of, note),
            Self::Script(scene) => scene.written_mut()?.change(of, note),
        }
    }

    pub(super) fn writing_mut(&mut self) -> Option<&mut CodeWriting> {
        match self {
            Self::Page(custom) => custom.writing_mut(),
            Self::Script(scene) => scene.written_mut()?.writing_mut(),
        }
    }

    pub(super) fn set_writing(&mut self, writing: CodeWriting) {
        match self {
            Self::Page(custom) => custom.set_writing(writing),
            Self::Script(scene) => scene.written_mut().expect(WRITTEN).set_writing(writing),
        }
    }

    pub(super) fn came_right(&mut self, version: PageVersion) {
        match self {
            Self::Page(custom) => {
                custom.came_right(version);
            }
            Self::Script(scene) => scene.written_mut().expect(WRITTEN).came_right(version),
        }
    }

    /// Whether the scene stays what it is: with no code of its own it goes
    /// back to its former kind.
    pub(super) fn came_wrong(&mut self, attempt: Attempt) -> bool {
        match self {
            Self::Page(custom) => {
                custom.came_wrong(attempt);
                custom.has_page()
            }
            Self::Script(scene) => scene.came_wrong(attempt),
        }
    }
}
