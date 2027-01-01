//! The job that gets a 3D scene ready (*3D scenes*), in seconds and for
//! free: it fetches the ground of a relief map, which only the user starts,
//! or has Blender show how a 3D model looks.

use std::collections::HashMap;
use std::time::SystemTime;

use bardo_domain::{
    BankError, Ground, GroundArea, JobFailure, JobFailureKind, ModelLook, Progress, ScenePlanId,
    Survey, THREE_D_FPS, VideoProjectId,
};
use bardo_media::blender::Scene;
use bardo_media::three_d::model;
use bardo_media::three_d::terrain::{MOST_TILE_BYTES, TileHeights, TilePlan};
use serde::{Deserialize, Serialize};

use super::{TURN, ThreeDStage, failure_of, files_failed, unexpected};
use crate::composed_scenes::JobMonitor;
use crate::jobs::{JobContext, JobHandler};

/// The longest side of a 3D model's picture.
const LOOK_SIDE: u32 = 640;
/// Enough for a picture that only shows how it looks.
const LOOK_SAMPLES: u32 = 32;
/// The most bytes the tiles of a ground may have together.
const MOST_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Setup {
    Ground,
    Look,
}

/// What a job that gets a scene ready works on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct SetupPayload {
    pub project: String,
    pub plan: String,
    pub scene: usize,
    pub what: Setup,
}

/// Runs them.
pub(crate) struct SetupHandler {
    pub(crate) stage: ThreeDStage,
}

impl JobHandler for SetupHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let payload: SetupPayload = serde_json::from_str(payload).map_err(unexpected)?;
        let project: VideoProjectId = crate::scenes::id(&payload.project)?;
        let plan: ScenePlanId = crate::scenes::id(&payload.plan)?;
        match payload.what {
            Setup::Ground => self.ground(project, plan, payload.scene, cx),
            Setup::Look => self.look(project, plan, payload.scene, cx),
        }
    }
}

fn refused(detail: String) -> JobFailure {
    JobFailure::new(JobFailureKind::DownloadRefused, detail)
}

fn tile_failure(error: &BankError) -> JobFailure {
    let kind = match error {
        BankError::Limit { .. } => JobFailureKind::LimitReached,
        BankError::Unreachable(_) => JobFailureKind::ProviderUnavailable,
        BankError::Answer(_) | BankError::NoKey | BankError::KeyRefused => {
            JobFailureKind::UnexpectedAnswer
        }
        BankError::Refused(_) | BankError::Gone => JobFailureKind::DownloadRefused,
        BankError::Write(_) => JobFailureKind::Files,
        BankError::Stopped => JobFailureKind::CutShort,
    };
    JobFailure::new(kind, format!("the elevation tiles: {error}"))
}

impl SetupHandler {
    fn ground(
        &self,
        project: VideoProjectId,
        plan: ScenePlanId,
        index: usize,
        cx: &JobContext,
    ) -> Result<(), JobFailure> {
        let Some(area) = self.area(project, plan, index)? else {
            return Ok(());
        };
        let tiles = TilePlan::of(area);
        let wanted = tiles.tiles();
        let (mut heights, mut said, mut bytes) = (HashMap::new(), Vec::new(), 0);
        for (done, tile) in wanted.iter().enumerate() {
            if cx.should_stop() {
                return Ok(());
            }
            let got = (self.stage.tiles)
                .tile(&tile.path(), MOST_TILE_BYTES as u64)
                .map_err(|error| tile_failure(&error))?;
            bytes += got.bytes.len();
            if bytes > MOST_BYTES {
                return Err(refused("the elevation tiles are larger than 8 MB".into()));
            }
            let read = TileHeights::read(&got.bytes)
                .map_err(|error| refused(format!("an elevation tile: {error}")))?;
            heights.insert(*tile, read);
            said.push(got.surveys);
            cx.report_progress(Progress::of(done as u64 + 1, wanted.len() as u64 + 1));
        }
        let grid = tiles
            .ground(&heights)
            .ok_or_else(|| refused("the elevation tiles do not cover the map".into()))?;
        let file = format!("ground-{}.bin", uuid::Uuid::new_v4());
        (self.stage.files)
            .write(project, &file, &grid.to_bytes())
            .map_err(files_failed)?;
        let ground = Ground {
            file: file.clone(),
            area,
            surveys: Survey::of_tiles(said.iter().map(Option::as_deref))
                .into_iter()
                .map(|survey| survey.code().to_owned())
                .collect(),
        };
        let taken = self
            .stage
            .change(project, plan, index, |scene| {
                // The map may be of another place by now.
                let ours = scene.map().map(GroundArea::of) == Some(area);
                if ours {
                    scene.set_ground(ground);
                }
                ours
            })
            .map_err(unexpected);
        if !matches!(taken, Ok(Some(true))) {
            self.stage.remove(project, [file]);
        }
        taken.map(|_| ())
    }

    fn area(
        &self,
        project: VideoProjectId,
        plan: ScenePlanId,
        index: usize,
    ) -> Result<Option<GroundArea>, JobFailure> {
        let plan = self.stage.plan(project, plan).map_err(unexpected)?;
        Ok(plan
            .as_ref()
            .and_then(|plan| plan.scenes().get(index)?.three_d_scene()?.map())
            .map(GroundArea::of))
    }

    fn look(
        &self,
        project: VideoProjectId,
        plan: ScenePlanId,
        index: usize,
        cx: &mut JobContext,
    ) -> Result<(), JobFailure> {
        let stage = &self.stage;
        let Ok(_blender) = stage.blender.try_lock() else {
            cx.defer(SystemTime::now() + TURN);
            return Ok(());
        };
        let Some(video) = stage.look(project).map_err(unexpected)? else {
            return Ok(());
        };
        let saved = stage.plan(project, plan).map_err(unexpected)?;
        let Some(shot) = saved
            .as_ref()
            .and_then(|plan| plan.scenes().get(index)?.three_d_scene()?.model())
        else {
            return Ok(());
        };
        let ready = stage.ready()?;
        let bytes = (stage.files.read(project, &shot.file.file)).map_err(files_failed)?;
        model::check(&shot.file.file, &bytes).map_err(files_failed)?;
        let (width, height) = video.size();
        let longest = width.max(height);
        let size = (
            LOOK_SIDE * width / longest / 2 * 2,
            LOOK_SIDE * height / longest / 2 * 2,
        );
        let moves = [(f64::from(shot.angle), 1.0)];
        let files = model::files(shot, bytes, &video.graphics, size, &moves, true);
        let files: Vec<(&str, &[u8])> = (files.iter())
            .map(|(name, bytes)| (*name, bytes.as_slice()))
            .collect();
        let scene = Scene {
            script: model::SCRIPT,
            files: &files,
            size,
            frames: 1,
            fps: THREE_D_FPS,
            samples: LOOK_SAMPLES,
        };
        let monitor = JobMonitor {
            cx: Some(cx),
            done: 0,
            total: 1,
        };
        let stills = match stage.room.stills(&ready, &scene, &[1], &monitor) {
            Ok(stills) => stills,
            Err(error) => return failure_of(&error).map_or(Ok(()), Err),
        };
        let told = || JobFailure::new(JobFailureKind::NotDrawn, "Blender said nothing of the file");
        let picture = stills.frames.into_iter().next().ok_or_else(told)?.picture;
        let facts = model::facts(&stills.told).ok_or_else(told)?;
        let hits = model::hits(&stills.told).ok_or_else(told)?;
        let id = uuid::Uuid::new_v4();
        let look = ModelLook {
            file: format!("look-{id}.png"),
            hits: format!("look-{id}.json"),
            of: shot.looks(),
            facts,
        };
        let kept = [look.file.clone(), look.hits.clone()];
        let written = bardo_media::frame_png(&picture)
            .map_err(files_failed)
            .and_then(|png| {
                (stage.files)
                    .write(project, &look.file, &png)
                    .map_err(files_failed)?;
                (stage.files)
                    .write(project, &look.hits, hits.to_json().as_bytes())
                    .map_err(files_failed)
            });
        let digest = shot.file.digest.clone();
        let taken = written.and_then(|()| {
            stage
                .change(project, plan, index, |scene| {
                    scene.set_model_look(&digest, look)
                })
                .map_err(unexpected)
        });
        if !matches!(taken, Ok(Some(true))) {
            stage.remove(project, kept);
        }
        taken.map(|_| ())
    }
}
