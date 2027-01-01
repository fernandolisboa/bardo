//! The job that has Blender draw 3D scenes (*Drawing in 3D*): free, and
//! minutes long. Each frame is kept as it comes, so a drawing that was
//! stopped goes on from its last one.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use bardo_domain::{
    DrawFinish, DrawnPlate, Job, JobFailure, JobFailureKind, JobKind, Make, NotDrawnWhy, PlateAsk,
    PlateOf, Progress, ScenePlanId, THREE_D_FPS, VideoProjectId, WritingMade,
};
use bardo_media::blender::{DrawError, Failure, Scene};
use bardo_media::ffmpeg::Monitor;
use bardo_media::three_d::{model, relief, written};
use serde::{Deserialize, Serialize};

use super::{TURN, ThreeDStage, Wanted, failure_of, files_failed, size_of, unexpected};
use crate::blender_room::Pace;
use crate::composed_scenes::JobMonitor;
use crate::jobs::{JobContext, JobHandler};

/// What a drawing job works on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DrawingPayload {
    pub project: String,
    pub plan: String,
    /// The scenes it draws, in the order it takes them.
    pub scenes: Vec<usize>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub quick: bool,
}

impl DrawingPayload {
    pub(super) fn of(job: &Job) -> Option<Self> {
        (job.kind() == JobKind::ThreeDDrawing)
            .then(|| serde_json::from_str(job.payload()).ok())
            .flatten()
    }

    pub(super) fn finish(&self) -> DrawFinish {
        match self.quick {
            true => DrawFinish::Quick,
            false => DrawFinish::Full,
        }
    }

    /// Those `job` has not been through yet.
    pub(super) fn left(&self, job: &Job) -> &[usize] {
        let done = done_of(job.checkpoint()).min(self.scenes.len());
        &self.scenes[done..]
    }
}

/// How many scenes a checkpoint says are over: *2 of 5 scenes*.
fn done_of(checkpoint: Option<&str>) -> usize {
    checkpoint
        .and_then(|text| text.split(' ').next()?.parse().ok())
        .unwrap_or(0)
}

/// Runs drawing jobs.
pub(crate) struct DrawingHandler {
    pub(crate) stage: ThreeDStage,
}

/// How one scene went.
enum Went {
    /// It has its clip, or wants none of this drawing any more.
    Over,
    Stopped,
    /// For it alone.
    NotDrawn(JobFailure),
}

/// Stops a drawing nobody would take in: the job was cancelled, the plan is
/// gone, or the scene was changed.
struct StillWanted<'a> {
    job: JobMonitor<'a>,
    wanted: &'a (dyn Fn() -> bool + Sync),
    looked: Mutex<Instant>,
    moved_on: AtomicBool,
}

/// How often a drawing looks whether its scene still wants it.
const LOOK_AGAIN: Duration = Duration::from_secs(5);

impl Monitor for StillWanted<'_> {
    fn should_stop(&self) -> bool {
        if self.job.should_stop() || self.moved_on.load(Ordering::Relaxed) {
            return true;
        }
        let Ok(mut looked) = self.looked.try_lock() else {
            return false;
        };
        if looked.elapsed() >= LOOK_AGAIN {
            *looked = Instant::now();
            if !(self.wanted)() {
                self.moved_on.store(true, Ordering::Relaxed);
                return true;
            }
        }
        false
    }

    fn progress(&self, fraction: f32) {
        self.job.progress(fraction);
    }
}

impl JobHandler for DrawingHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let payload: DrawingPayload = serde_json::from_str(payload).map_err(unexpected)?;
        let project: VideoProjectId = crate::scenes::id(&payload.project)?;
        let plan: ScenePlanId = crate::scenes::id(&payload.plan)?;
        let Ok(_blender) = self.stage.blender.try_lock() else {
            cx.defer(SystemTime::now() + TURN);
            return Ok(());
        };
        let total = payload.scenes.len();
        let mut failed: Option<JobFailure> = None;
        for done in done_of(cx.checkpoint())..total {
            if cx.should_stop() {
                return Ok(());
            }
            let monitor = JobMonitor {
                cx: Some(cx),
                done,
                total,
            };
            let index = payload.scenes[done];
            let made = WritingMade::new(cx.id(), SystemTime::now());
            match self.draw(project, plan, index, payload.finish(), made, monitor)? {
                Went::Over => {}
                Went::Stopped => return Ok(()),
                Went::NotDrawn(failure) => {
                    failed.get_or_insert(failure);
                }
            }
            cx.save_checkpoint(
                format!("{} of {total} scenes", done + 1),
                Progress::of(done as u64 + 1, total as u64),
            )
            .map_err(unexpected)?;
        }
        failed.map_or(Ok(()), Err)
    }
}

/// What Blender is given for a scene.
struct Order {
    of: PlateOf,
    script: &'static str,
    files: relief::Files,
}

impl DrawingHandler {
    fn draw(
        &self,
        project: VideoProjectId,
        plan: ScenePlanId,
        index: usize,
        finish: DrawFinish,
        made: WritingMade,
        job: JobMonitor<'_>,
    ) -> Result<Went, JobFailure> {
        let stage = &self.stage;
        let asked = |failure: &JobFailure| {
            JobFailure::new(
                failure.kind,
                format!("scene {} was not drawn: {}", index + 1, failure.detail),
            )
        };
        let Some((scene, wanted)) = (stage.scene_now(project, plan, index)).map_err(unexpected)?
        else {
            return Ok(Went::Over);
        };
        let Some(ask) = scene.plate_ask(&wanted.wants()) else {
            return Ok(Went::Over);
        };
        let (cx, done, total) = (job.cx, job.done, job.total);
        let ready = stage.ready()?;
        // A script was written for one frame, and is drawn for it.
        let aspect = (scene.script().filter(|_| scene.make() == Make::Written))
            .map_or(wanted.look.aspect, |script| script.aspect());
        let size = finish.size(size_of(aspect));
        let frames = ask.frames();
        // One that came in a package may be longer than any Bardo takes.
        let refused = (scene.script().filter(|_| scene.make() == Make::Written))
            .and_then(|script| written::refusal(&script.page));
        if let Some(why) = refused {
            let failure = JobFailure::new(JobFailureKind::NotDrawn, why);
            self.not_drawn(project, plan, index, ask, NotDrawnWhy::Scene, &failure)?;
            return Ok(Went::NotDrawn(asked(&failure)));
        }
        let order = match self.order(project, &scene, &wanted, &ask, size) {
            Ok(Some(order)) => order,
            Ok(None) => return Ok(Went::Over),
            Err(failure) => {
                self.not_drawn(project, plan, index, ask, NotDrawnWhy::Files, &failure)?;
                return Ok(Went::NotDrawn(asked(&failure)));
            }
        };
        let file = format!("drawn-{}.mp4", uuid::Uuid::new_v4());
        let path = stage.files.path(project, &file);
        let encoder = stage
            .media
            .encoders()
            .and_then(|encoders| encoders.for_drawn_clips());
        let still = || match stage.scene_now(project, plan, index) {
            Ok(Some((scene, wanted))) => scene.plate_ask(&wanted.wants()).as_ref() == Some(&ask),
            Ok(None) => false,
            // Read again in a moment.
            Err(_) => true,
        };
        let monitor = StillWanted {
            job,
            wanted: &still,
            looked: Mutex::new(Instant::now()),
            moved_on: AtomicBool::new(false),
        };
        let files: Vec<(&str, &[u8])> = (order.files.iter())
            .map(|(name, bytes)| (*name, bytes.as_slice()))
            .collect();
        let drawn = encoder.map_err(DrawError::from).and_then(|encoder| {
            stage.room.clip(
                &ready,
                &Scene {
                    script: order.script,
                    files: &files,
                    size,
                    frames,
                    fps: THREE_D_FPS,
                    samples: finish.samples(),
                },
                &format!("{project}-{index}"),
                &|| stage.media.plate_writer(&path, size, encoder),
                &monitor,
            )
        });
        let moved_on = monitor.moved_on.load(Ordering::Relaxed);
        let drawn = match drawn {
            Ok(drawn) => drawn,
            Err(error) => {
                let _ = stage.files.remove(project, &file);
                let Some(failure) = failure_of(&error) else {
                    return Ok(match moved_on {
                        true => Went::Over,
                        false => Went::Stopped,
                    });
                };
                let why = match &error {
                    DrawError::CannotBeDrawn(_) => NotDrawnWhy::Scene,
                    DrawError::CannotRun(Failure::DiskFull)
                    | DrawError::Media(_)
                    | DrawError::Files(_) => NotDrawnWhy::Files,
                    DrawError::CannotRun(_) | DrawError::Cancelled => NotDrawnWhy::Blender,
                };
                self.not_drawn(project, plan, index, ask, why, &failure)?;
                // A Blender that does not run draws no other scene either.
                return match why {
                    NotDrawnWhy::Blender => Err(asked(&failure)),
                    _ => Ok(Went::NotDrawn(asked(&failure))),
                };
            }
        };
        let of = match (order.of, model::facts(&drawn.told)) {
            // How far its camera stands is worked out for this frame.
            (PlateOf::Model { shot, .. }, Some(facts)) => PlateOf::Model { shot, facts },
            (of, _) => of,
        };
        if let Some(frame) = drawn.frame {
            let pace = Pace {
                device: ready.with.device,
                make: scene.make(),
                finish,
            };
            stage.room.learn_pace(pace, frame);
        }
        let plate = DrawnPlate {
            file: file.clone(),
            of,
            finish,
            size,
            frames,
            blender: ready.version,
            device: ready.with.device.code().to_owned(),
            frame: drawn.frame,
            made: Some(made),
        };
        let taken = stage
            .change(project, plan, index, |scene| scene.add_plate(ask, plate))
            .map_err(unexpected);
        if !matches!(taken, Ok(Some(()))) {
            stage.remove(project, [file]);
            taken?;
            return Ok(Went::Over);
        }
        let monitor = JobMonitor { cx, done, total };
        // The clip plays without them, and they are written by themselves
        // later if this stops.
        match stage.write_names(project, plan, index, &Quiet(&monitor)) {
            Ok(_) => Ok(Went::Over),
            Err(failure) => Ok(Went::NotDrawn(asked(&failure))),
        }
    }

    /// What `scene` is drawn from: `None` when it has not all of it.
    fn order(
        &self,
        project: VideoProjectId,
        scene: &bardo_domain::ThreeDScene,
        wanted: &Wanted,
        ask: &PlateAsk,
        size: (u32, u32),
    ) -> Result<Option<Order>, JobFailure> {
        let stage = &self.stage;
        let graphics = &wanted.look.graphics;
        Ok(match scene.make() {
            Make::Map => {
                let (Some(map), Some(ground)) = (scene.map(), scene.ground_for_map()) else {
                    return Ok(None);
                };
                let grid = stage.grid(project, &ground.file)?;
                Some(Order {
                    of: PlateOf::Map {
                        map: Box::new(map.clone()),
                        ground: ground.clone(),
                    },
                    script: relief::SCRIPT,
                    files: relief::files(map, &grid, graphics, size, ask.frames(), ask.seconds()),
                })
            }
            Make::Model => {
                let Some((shot, look)) =
                    (scene.model()).and_then(|shot| Some((shot, shot.look.as_ref()?)))
                else {
                    return Ok(None);
                };
                let bytes = (stage.files.read(project, &shot.file.file)).map_err(files_failed)?;
                // It may have come in a package: looked at again.
                model::check(&shot.file.file, &bytes).map_err(files_failed)?;
                let moves = shot.moves(ask.frames());
                Some(Order {
                    of: PlateOf::Model {
                        shot: Box::new(shot.clone()),
                        facts: look.facts,
                    },
                    script: model::SCRIPT,
                    files: model::files(shot, bytes, graphics, size, &moves, false),
                })
            }
            Make::Written => {
                // One that came from elsewhere runs only once the user asked
                // for its own scene.
                let script = (scene.script()).filter(|_| !scene.waits_for_the_users_draw());
                let (Some(script), Some(record)) = (script, scene.written()) else {
                    return Ok(None);
                };
                Some(Order {
                    of: PlateOf::Written {
                        script: script.page.clone(),
                    },
                    script: written::SCRIPT,
                    files: written::files(&script.page, &record.cues(ask), &graphics.colours),
                })
            }
        })
    }

    /// Says on the scene why it was not drawn.
    fn not_drawn(
        &self,
        project: VideoProjectId,
        plan: ScenePlanId,
        index: usize,
        ask: PlateAsk,
        why: NotDrawnWhy,
        failure: &JobFailure,
    ) -> Result<(), JobFailure> {
        self.stage
            .change(project, plan, index, |scene| {
                scene.failed(ask, why, failure.detail.clone());
            })
            .map(|_| ())
            .map_err(unexpected)
    }
}

/// Stops with the job and moves no progress: its step is the drawing.
struct Quiet<'a>(&'a JobMonitor<'a>);

impl Monitor for Quiet<'_> {
    fn should_stop(&self) -> bool {
        self.0.should_stop()
    }
}
