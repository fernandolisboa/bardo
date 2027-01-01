//! What the screens ask of 3D scenes: where each stands, how long drawing
//! takes, and what a map looks like from above before anything is drawn.

use std::path::PathBuf;
use std::time::Duration;

use bardo_domain::{
    DrawFinish, GeoPoint, Graphics, HitGrid, Job, JobKind, Make, MapError, MapName, ModelError,
    NotDrawnWhy, ReliefMap, RepositoryError, Scene, SceneKind, ScenePlan, SceneWords, SubjectError,
    ThreeDScene, ThreeDState, UiLanguage, UnseenPlaces, ValueFlag, VideoProject, VideoProjectId,
    drawn_frames, unseen_places,
};
use bardo_media::three_d::relief;

use super::setup::Setup;
use super::{ThreeDSceneError, ThreeDStage, Wanted};
use crate::blender_room::NotReady;
use crate::composed_scenes::{PreviewFrame, scene_words};
use crate::custom_scenes::{CodeKind, WritingEstimate, WritingsView};
use crate::{Bardo, Text};

/// Why a 3D scene holds its video's Scenes stage and the render.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreeDHold {
    /// A map with no ground, a 3D model with no file or never looked at.
    ToSetUp,
    /// A written scene with no script.
    ToWrite,
    /// Its writing stopped, and it has no script to stay with.
    Stopped,
    WordsChanged,
    ToDraw,
    /// It was tried, and was not drawn.
    NotDrawn,
    /// Bardo writes its names by itself, in seconds.
    ToName,
}

/// How many 3D scenes hold a video's Scenes stage and its render, by why.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ThreeDHolds {
    pub to_set_up: usize,
    pub to_write: usize,
    pub stopped: usize,
    pub words_changed: usize,
    pub to_draw: usize,
    pub not_drawn: usize,
    pub to_name: usize,
}

impl ThreeDHolds {
    pub(crate) fn of(holds: impl IntoIterator<Item = ThreeDHold>) -> Self {
        let mut all = Self::default();
        for hold in holds {
            *match hold {
                ThreeDHold::ToSetUp => &mut all.to_set_up,
                ThreeDHold::ToWrite => &mut all.to_write,
                ThreeDHold::Stopped => &mut all.stopped,
                ThreeDHold::WordsChanged => &mut all.words_changed,
                ThreeDHold::ToDraw => &mut all.to_draw,
                ThreeDHold::NotDrawn => &mut all.not_drawn,
                ThreeDHold::ToName => &mut all.to_name,
            } += 1;
        }
        all
    }

    pub fn all(self) -> usize {
        self.to_set_up
            + self.to_write
            + self.stopped
            + self.words_changed
            + self.to_draw
            + self.not_drawn
            + self.to_name
    }
}

/// Why a scene could not be drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreeDNotDrawn {
    pub why: NotDrawnWhy,
    /// What Blender or the sidecar said, in English.
    pub detail: String,
}

/// What a job does with a 3D scene now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreeDWork {
    /// A drawing waits for its turn.
    Waits,
    /// Frame `at` of `of`, with how long the rest takes.
    Draws {
        at: u32,
        of: u32,
        left: Option<Duration>,
    },
    /// Its ground is fetched.
    Fetches,
    /// Blender shows how its 3D model looks.
    Looks,
}

/// What the Scenes stage knows of one 3D scene beyond the scene.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreeDSceneView {
    pub state: ThreeDState,
    pub hold: Option<ThreeDHold>,
    pub work: Option<ThreeDWork>,
    pub not_drawn: Option<ThreeDNotDrawn>,
    /// The value check's flags: each name by its place, `None` for the
    /// metres the water rises.
    pub flags: Vec<(Option<usize>, ValueFlag)>,
    /// How long drawing it takes, and a *Quick version*; `None` with no
    /// Blender that passed.
    pub full: Option<Duration>,
    pub quick: Option<Duration>,
    /// Whether it has all a drawing needs, whatever clip it has.
    pub can_draw: bool,
    /// Whether the job at work now writes its script, or will.
    pub being_written: bool,
    /// What *Write it* or *Go on* costs, when one of them is there.
    pub estimate: Option<WritingEstimate>,
    /// Its script was written for another frame than the video's: its clip
    /// plays whole, with bars.
    pub other_frame: bool,
    /// Its script came from another Bardo and never ran on this computer:
    /// only the user's own *Draw it* runs it.
    pub from_outside: bool,
}

/// What the Scenes stage knows of its 3D scenes.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreeDScenesView {
    /// Each scene's, by its place in the plan; `None` for another kind.
    pub scenes: Vec<Option<ThreeDSceneView>>,
    /// The scenes *Draw 3D scenes (n)* draws, and how long that takes.
    pub to_draw: Vec<usize>,
    pub time: Option<Duration>,
    /// The writing of its written scenes.
    pub written: WritingsView,
    /// Why nothing can be drawn now; `None` when something can.
    pub not_ready: Option<NotReady>,
    /// Whether another scene may be made one: a Blender passed its test,
    /// and the video is no ad.
    pub offered: bool,
    /// The language places are named in: the video's.
    pub language: UiLanguage,
    /// The latest drawing job of the video, the latest that got a scene
    /// ready and the latest that wrote names.
    pub drawing: Option<Job>,
    pub setup: Option<Job>,
    pub naming: Option<Job>,
}

impl Default for ThreeDScenesView {
    fn default() -> Self {
        Self {
            scenes: Vec::new(),
            to_draw: Vec::new(),
            time: None,
            written: WritingsView::default(),
            not_ready: Some(NotReady::Test),
            offered: false,
            language: UiLanguage::EnUs,
            drawing: None,
            setup: None,
            naming: None,
        }
    }
}

impl ThreeDScenesView {
    pub fn holds(&self) -> ThreeDHolds {
        ThreeDHolds::of(self.scenes.iter().flatten().filter_map(|scene| scene.hold))
    }

    pub fn scene(&self, index: usize) -> Option<&ThreeDSceneView> {
        self.scenes.get(index)?.as_ref()
    }

    /// Whether the plan has a 3D scene.
    pub fn any(&self) -> bool {
        self.scenes.iter().any(Option::is_some)
    }

    /// Whether a job writes, draws, gets ready or names a scene, or will.
    pub fn is_busy(&self) -> bool {
        [
            &self.written.writing,
            &self.drawing,
            &self.setup,
            &self.naming,
        ]
        .into_iter()
        .flatten()
        .any(|job| job.state().is_active())
    }

    /// How many scenes wait for the user's own *Draw it*, for their script
    /// came from elsewhere.
    pub fn to_ask(&self) -> usize {
        (self.scenes.iter().flatten())
            .filter(|scene| scene.from_outside && scene.work.is_none())
            .filter(|scene| matches!(scene.hold, Some(ThreeDHold::ToDraw | ThreeDHold::NotDrawn)))
            .count()
    }

    pub fn flagged(&self) -> usize {
        (self.scenes.iter().flatten())
            .map(|scene| scene.flags.len())
            .sum()
    }
}

impl ThreeDSceneError {
    /// What the projects screen says.
    pub fn message(&self) -> Text {
        match self {
            Self::InAnAd => Text::ThreeDNotInAd,
            Self::NotReady(NotReady::Test) => Text::ThreeDNeedsTest,
            Self::NotReady(NotReady::Card(_)) => Text::ThreeDCardFailed,
            Self::Map(error) => match error {
                MapError::Centre => Text::ThreeDMapCentreBad,
                MapError::Width => Text::ThreeDMapWidthBad,
                MapError::Height => Text::ThreeDMapHeightBad,
                MapError::TooManyNames => Text::ThreeDMapTooManyNames,
                MapError::Name(_) => Text::ThreeDNameBad,
                MapError::NameOutside(_) => Text::ThreeDMapNameOutside,
                MapError::RouteLength => Text::ThreeDMapRouteLength,
                MapError::RouteOutside(_) => Text::ThreeDMapRouteOutside,
                MapError::NoRoute => Text::ThreeDMapNoRoute,
                MapError::Rise => Text::ThreeDMapRiseBad,
                MapError::Word => Text::ThreeDWordBad,
            },
            Self::Model(error) => match error {
                ModelError::Angle => Text::ThreeDModelAngleBad,
                ModelError::TooManyNames => Text::ThreeDModelTooManyNames,
                ModelError::Name(_) => Text::ThreeDNameBad,
                ModelError::NameOutside(_) => Text::ThreeDModelNameOutside,
                ModelError::Word => Text::ThreeDWordBad,
                ModelError::Facts => Text::ThreeDModelBroken,
            },
            Self::Subject(SubjectError::Empty) => Text::CustomSubjectEmpty,
            Self::Subject(SubjectError::TooLong(_)) => Text::CustomTooLong,
            Self::Nothing => Text::ThreeDNothing,
            Self::Newer => Text::ThreeDNewer,
            Self::AtWork => Text::ThreeDAtWork,
            Self::Scene(error) => error.message(),
        }
    }
}

fn hold_of(scene: &Scene, wanted: &Wanted) -> Option<ThreeDHold> {
    let wants = wanted.wants();
    let state = scene.three_d_state(&wants)?;
    Some(match state {
        ThreeDState::ToSetUp => ThreeDHold::ToSetUp,
        ThreeDState::ToWrite => ThreeDHold::ToWrite,
        ThreeDState::Stopped { has_script: false } => ThreeDHold::Stopped,
        ThreeDState::WordsChanged => ThreeDHold::WordsChanged,
        ThreeDState::ToDraw => match scene.three_d_scene()?.not_drawn(&wants) {
            Some(_) => ThreeDHold::NotDrawn,
            None => ThreeDHold::ToDraw,
        },
        ThreeDState::ToName => ThreeDHold::ToName,
        ThreeDState::Stopped { has_script: true }
        | ThreeDState::Review
        | ThreeDState::Ready { .. }
        | ThreeDState::Newer => return None,
    })
}

/// A map from straight above, worked out by Bardo with no Blender: what its
/// form shows. Drawn off the window's thread.
#[derive(Clone)]
pub struct MapPreview {
    stage: ThreeDStage,
    project: VideoProjectId,
    ground: String,
    map: ReliefMap,
    graphics: Graphics,
    size: (u32, u32),
    frames: u32,
    words: SceneWords,
}

/// A map from above, as drawn.
#[derive(Debug)]
pub struct MapDrawn {
    pub picture: PreviewFrame,
    /// What the video's camera does not show when it is due.
    pub unseen: UnseenPlaces,
}

impl std::fmt::Debug for MapPreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MapPreview")
            .field("ground", &self.ground)
            .field("map", &self.map)
            .finish_non_exhaustive()
    }
}

/// The same picture and the same places, whatever its names say.
impl PartialEq for MapPreview {
    fn eq(&self, other: &Self) -> bool {
        let drawn = |map: &ReliefMap| ReliefMap {
            names: (map.names.iter())
                .map(|name| MapName {
                    text: String::new(),
                    ..name.clone()
                })
                .collect(),
            ..map.clone()
        };
        self.ground == other.ground
            && self.graphics == other.graphics
            && (self.size, self.frames) == (other.size, other.frames)
            && self.words == other.words
            && drawn(&self.map) == drawn(&other.map)
    }
}

impl MapPreview {
    /// The square around the map's centre, `side` pixels wide.
    pub fn draw(&self, side: u32) -> Result<MapDrawn, String> {
        let grid = self
            .stage
            .grid(self.project, &self.ground)
            .map_err(|failure| failure.detail)?;
        let picture = relief::preview(&self.map, &grid, &self.graphics, side);
        let (width, height) = picture.dimensions();
        let rgba = picture
            .pixels()
            .flat_map(|pixel| [pixel[0], pixel[1], pixel[2], 255])
            .collect();
        Ok(MapDrawn {
            picture: PreviewFrame {
                width,
                height,
                rgba,
            },
            unseen: unseen_places(&self.map, &grid, self.size, self.frames, &self.words),
        })
    }
}

/// Where `point` is on the picture of `map`, from its left and its top as
/// shares of its side; outside 0 to 1 past it.
pub fn place_on_map(map: &ReliefMap, point: GeoPoint) -> (f64, f64) {
    relief::preview_place(map, point)
}

/// The point at `x` and `y` of the picture of `map`: [`place_on_map`],
/// backwards.
pub fn point_on_map(map: &ReliefMap, x: f64, y: f64) -> Option<GeoPoint> {
    let width = f64::from(map.width_km);
    let (latitude, longitude) = (map.centre.at).from_here((x - 0.5) * width, (0.5 - y) * width);
    GeoPoint::new(latitude, longitude)
        .filter(|_| (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y))
}

/// The names of a scene the value check flags, by their place: `None` for the
/// metres of a rise.
pub(crate) type FlaggedNames = Vec<(Option<usize>, ValueFlag)>;

impl Bardo {
    /// What a 3D scene shows, for a row: *3D · Grand Canyon*. None for any
    /// other scene.
    pub fn three_d_said(&self, scene: &Scene) -> Option<String> {
        if !scene.is_three_d_scene() {
            return None;
        }
        let kind = self.text(Text::SceneKindName(SceneKind::ThreeD));
        let Some(kept) = scene.three_d_scene() else {
            return Some(kind.into_owned());
        };
        let (what, make) = match kept.make() {
            Make::Map => (
                (kept.map()).and_then(|map| map.centre.name.clone()),
                Text::ThreeDMakeMap,
            ),
            Make::Model => (
                kept.model().map(|shot| shot.file.name.clone()),
                Text::ThreeDMakeModel,
            ),
            Make::Written => (
                (kept.written()).map(|written| written.record().subject().to_owned()),
                Text::ThreeDMakeWritten,
            ),
        };
        let what = what.unwrap_or_else(|| self.text(make).into_owned());
        Some(format!("{kind} · {what}"))
    }

    /// How long drawing takes, as people say it: *about 40 s*, *about 14
    /// min*, *about 3 h*.
    pub fn drawing_time_said(&self, time: Duration) -> String {
        let seconds = time.as_secs_f64();
        let (text, n) = match seconds {
            ..55.0 => (Text::ThreeDSeconds, (seconds / 5.0).ceil().max(1.0) * 5.0),
            ..5_370.0 => (Text::ThreeDMinutes, (seconds / 60.0).round().max(1.0)),
            _ => (Text::ThreeDHours, (seconds / 3_600.0).round().max(2.0)),
        };
        self.text_with(text, &[("n", &format!("{n:.0}"))])
    }

    /// Where each scene of `plan` stands as a 3D scene.
    pub(super) fn three_d_states(
        &self,
        plan: &ScenePlan,
    ) -> Result<Vec<Option<ThreeDState>>, RepositoryError> {
        self.three_d_each(plan, |scene, wanted| scene.three_d_state(&wanted.wants()))
    }

    fn three_d_each<T>(
        &self,
        plan: &ScenePlan,
        read: impl Fn(&Scene, &Wanted) -> Option<T>,
    ) -> Result<Vec<Option<T>>, RepositoryError> {
        let nothing = || plan.scenes().iter().map(|_| None).collect();
        if !plan.scenes().iter().any(Scene::is_three_d_scene) {
            return Ok(nothing());
        }
        let Some(look) = self.three_d.look(plan.project)? else {
            return Ok(nothing());
        };
        let narration = self.narrations.narration(plan.project)?;
        Ok((plan.scenes().iter())
            .map(|scene| {
                let wanted = Wanted::of(scene, narration.as_ref(), &look);
                read(scene, &wanted).filter(|_| scene.is_three_d_scene())
            })
            .collect())
    }

    /// The 3D scenes (from 0) of `project` that hold its render, each with
    /// why.
    pub(crate) fn three_d_scenes_holding(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<(usize, ThreeDHold)>, RepositoryError> {
        let Some(plan) = self.scene_plans.scene_plan(project)? else {
            return Ok(Vec::new());
        };
        let holds = self.three_d_each(&plan, hold_of)?;
        Ok((holds.into_iter().enumerate())
            .filter_map(|(index, hold)| Some((index, hold?)))
            .collect())
    }

    pub(crate) fn three_d_holds(
        &self,
        project: VideoProjectId,
    ) -> Result<ThreeDHolds, RepositoryError> {
        let holding = self.three_d_scenes_holding(project)?;
        Ok(ThreeDHolds::of(holding.into_iter().map(|(_, hold)| hold)))
    }

    /// The scenes (from 0) of `plan` that show a *Quick version*.
    pub(crate) fn quick_three_d(&self, plan: &ScenePlan) -> Result<Vec<usize>, RepositoryError> {
        let quick = self.three_d_each(plan, |scene, wanted| {
            Some(scene.three_d_scene()?.plays_quick(&wanted.wants()))
        })?;
        Ok((quick.into_iter().enumerate())
            .filter(|(_, quick)| *quick == Some(true))
            .map(|(index, _)| index)
            .collect())
    }

    /// How long drawing `scenes` of `plan` takes.
    pub(crate) fn drawing_time(&self, plan: &ScenePlan, scenes: &[usize]) -> Option<Duration> {
        scenes
            .iter()
            .map(|index| {
                let scene = plan.scenes().get(*index)?;
                let make = scene.three_d_scene()?.make();
                let frames = drawn_frames(scene.duration());
                self.blender.time_for(make, DrawFinish::Full, frames)
            })
            .sum()
    }

    /// What the value check flags in `plan`'s 3D scenes.
    pub(crate) fn flagged_names(
        &self,
        video: &VideoProject,
        plan: &ScenePlan,
    ) -> Result<Vec<FlaggedNames>, RepositoryError> {
        let none = || plan.scenes().iter().map(|_| Vec::new()).collect();
        if video.is_ad() || !plan.scenes().iter().any(Scene::is_three_d_scene) {
            return Ok(none());
        }
        let Some(dossier) = self.dossiers.dossier(video.id)? else {
            return Ok(none());
        };
        let language = self.custom.facts_of(video.clone())?.language;
        Ok((plan.scenes().iter())
            .map(|scene| {
                let three_d = scene.three_d_scene().filter(|_| scene.is_three_d_scene());
                three_d
                    .map(|scene| scene.check_values(&dossier, language))
                    .unwrap_or_default()
            })
            .collect())
    }

    /// What the Scenes stage knows of `plan`'s 3D scenes.
    pub(crate) fn three_d_scenes_view(
        &self,
        video: &VideoProject,
        plan: Option<&ScenePlan>,
    ) -> Result<ThreeDScenesView, RepositoryError> {
        let Some(plan) = plan.filter(|_| !video.is_ad()) else {
            return Ok(ThreeDScenesView::default());
        };
        let may = self.blender.may_draw();
        let offered = !matches!(may, Err(NotReady::Test));
        let mut view = ThreeDScenesView {
            written: self.writings_view(CodeKind::Script, video, plan)?,
            not_ready: may.err(),
            offered,
            language: super::plan::names_language(
                self.themes.as_ref(),
                self.channels.as_ref(),
                video.id,
            )?,
            ..ThreeDScenesView::default()
        };
        // A change of a script may wait while the scene shows something else.
        let aside = |scene: &Scene| {
            (scene.three_d_scene().filter(|_| !scene.is_three_d_scene()))
                .and_then(ThreeDScene::written_aside)
        };
        if !(plan.scenes().iter()).any(|scene| scene.is_three_d_scene() || aside(scene).is_some()) {
            return Ok(view);
        }
        let mut writings = std::mem::take(&mut view.written.scenes).into_iter();
        let look = self.three_d.look_of(video)?;
        let narration = self.narrations.narration(video.id)?;
        let mut flags = self.flagged_names(video, plan)?;
        let setups: Vec<_> = self.setups_of(plan).collect();
        let drawings = self.drawings_of(plan);
        let time = |scene: &Scene, make: Make, finish| {
            (self.blender).time_for(make, finish, drawn_frames(scene.duration()))
        };
        let work = |index: usize, scene: &Scene, make: Make| {
            for (_, setup) in &setups {
                if setup.scene == index {
                    return Some(match setup.what {
                        Setup::Ground => ThreeDWork::Fetches,
                        Setup::Look => ThreeDWork::Looks,
                    });
                }
            }
            let (job, payload) =
                (drawings.iter()).find(|(job, payload)| payload.left(job).contains(&index))?;
            let left = payload.left(job);
            if left.first() != Some(&index) || !self.jobs.runs_here(job.id()) {
                return Some(ThreeDWork::Waits);
            }
            let done = payload.scenes.len() - left.len();
            let whole = u64::from(job.progress().permille()) * payload.scenes.len() as u64;
            let share = whole.saturating_sub(done as u64 * 1_000).min(1_000);
            let of = drawn_frames(scene.duration());
            let at = (u64::from(of) * share / 1_000) as u32;
            let left = time(scene, make, payload.finish())
                .map(|whole| whole.mul_f64((1_000 - share) as f64 / 1_000.0));
            Some(ThreeDWork::Draws { at, of, left })
        };
        let scenes = (plan.scenes().iter().enumerate())
            .map(|(index, scene)| {
                let wanted = Wanted::of(scene, narration.as_ref(), &look);
                let wants = wanted.wants();
                let writing = writings.next().unwrap_or_default();
                let state = scene.three_d_state(&wants).or_else(|| aside(scene))?;
                let kept = scene.three_d_scene();
                let shown = kept.filter(|_| scene.is_three_d_scene());
                let make = kept.map(|kept| kept.make()).unwrap_or_default();
                Some(ThreeDSceneView {
                    state,
                    hold: hold_of(scene, &wanted),
                    work: work(index, scene, make),
                    not_drawn: shown.and_then(|kept| kept.not_drawn(&wants)).map(|not| {
                        ThreeDNotDrawn {
                            why: not.why,
                            detail: not.detail.clone(),
                        }
                    }),
                    flags: std::mem::take(&mut flags[index]),
                    full: time(scene, make, DrawFinish::Full),
                    quick: time(scene, make, DrawFinish::Quick),
                    can_draw: shown.is_some_and(|kept| kept.plate_ask(&wants).is_some()),
                    being_written: writing.being_written,
                    estimate: writing.estimate,
                    other_frame: shown
                        .filter(|kept| kept.make() == Make::Written)
                        .and_then(ThreeDScene::script)
                        .is_some_and(|script| script.aspect() != look.aspect),
                    from_outside: shown.is_some_and(ThreeDScene::waits_for_the_users_draw),
                })
            })
            .collect();
        let to_draw = self.three_d_to_draw(plan)?;
        let latest = |kind: JobKind| self.latest_job(kind, video.id);
        Ok(ThreeDScenesView {
            scenes,
            time: self.drawing_time(plan, &to_draw),
            to_draw,
            drawing: latest(JobKind::ThreeDDrawing),
            setup: latest(JobKind::ThreeDSetup),
            naming: latest(JobKind::ThreeDNames),
            ..view
        })
    }

    /// Where the clip of 3D `scene` is, while it has one.
    pub fn three_d_clip_path(&self, project: VideoProjectId, scene: &Scene) -> Option<PathBuf> {
        let clip = scene.three_d()?.clip()?;
        Some(self.files.path(project, &clip.file))
    }

    /// Where the picture of its 3D model is.
    pub fn model_look_path(&self, project: VideoProjectId, scene: &Scene) -> Option<PathBuf> {
        let look = scene.three_d_scene()?.model()?.look.as_ref()?;
        Some(self.files.path(project, &look.file))
    }

    /// Where each place of that picture is on the 3D model: reads a small
    /// file.
    pub fn model_hits(&self, project: VideoProjectId, scene: &Scene) -> Option<HitGrid> {
        let look = scene.three_d_scene()?.model()?.look.as_ref()?;
        let bytes = self.files.read(project, &look.hits).ok()?;
        HitGrid::read(std::str::from_utf8(&bytes).ok()?).ok()
    }

    /// What `map`, of scene `index`, looks like from above: `None` until
    /// the ground of its place and width is here.
    pub fn map_preview(
        &self,
        project: VideoProjectId,
        index: usize,
        map: &ReliefMap,
    ) -> Result<Option<MapPreview>, ThreeDSceneError> {
        let video = self.scenes_project(project)?;
        let plan = self.own_plan(project)?;
        let area = bardo_domain::GroundArea::of(map);
        let ground = (plan.scene(index)?.three_d_scene())
            .and_then(|scene| scene.ground())
            .filter(|ground| ground.area == area);
        let Some(ground) = ground else {
            return Ok(None);
        };
        Ok(Some(MapPreview {
            stage: self.three_d.clone(),
            project,
            ground: ground.file.clone(),
            map: map.clone(),
            graphics: self.video_graphics(&video)?,
            size: self.three_d.look_of(&video)?.size(),
            frames: drawn_frames(plan.scene(index)?.duration()),
            words: scene_words(
                self.narrations.narration(project)?.as_ref(),
                plan.scene(index)?,
            ),
        }))
    }
}
