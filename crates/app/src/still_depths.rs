//! The depth of the stills a cut moves with depth (#480): read once per
//! still by the depth model on this computer, and kept beside the still as
//! a gray picture named after it. A still's file never changes once
//! written (a new picture is a new file), so a depth that is there is
//! current.
//!
//! One job per project makes the missing ones, one still after another,
//! while the editor is open; its preview plays a still without depth until
//! its depth is there. A still that fails does not stop the others: the
//! job fails at the end naming each, and they wait for the user to try
//! again. A render makes any that is still missing before it draws, so a
//! video run ahead has them too, and leaves depth out of a still whose
//! depth cannot be made rather than fail.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bardo_domain::{
    DepthEstimator, JobFailure, JobFailureKind, Progress, ProjectFiles, StillDepth, VideoProjectId,
    VisionModels,
};
use bardo_media::ffmpeg::{ClipSource, RenderPlan};
use bardo_media::{MediaEngine, depth_png};
use serde::{Deserialize, Serialize};

use crate::jobs::{JobContext, JobHandler};
use crate::product_cutouts::LocalModels;
use crate::proxies::{MediaTrouble, ProxiesCheckpoint, ProxyFailure};
use crate::scenes::{id, parse, to_json};

/// How long the job, or a render, waits while a product is cut out of its
/// photo.
pub(crate) const CUT_WAIT: Duration = Duration::from_secs(2);

/// The name of the depth of the still `file`.
pub(crate) fn depth_name(file: &str) -> String {
    format!("depth-{file}.png")
}

/// The stills a depth job works on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DepthsPayload {
    pub(crate) project: String,
    pub(crate) stills: Vec<String>,
}

/// Makes depths: the job's and a render's.
#[derive(Clone)]
pub(crate) struct DepthMaker {
    pub(crate) files: Arc<dyn ProjectFiles>,
    pub(crate) media: Arc<dyn MediaEngine>,
    pub(crate) vision: Arc<dyn VisionModels>,
    pub(crate) local_models: LocalModels,
    /// Held over each still, so the job and a render never write the same
    /// depth at once.
    pub(crate) turn: Arc<Mutex<()>>,
}

/// The depth model for each way up a still may be, loaded at its first
/// still, with the state it had then.
#[derive(Default)]
pub(crate) struct LoadedDepth {
    wide: Option<(Box<dyn DepthEstimator>, Vec<u8>)>,
    tall: Option<(Box<dyn DepthEstimator>, Vec<u8>)>,
}

impl DepthMaker {
    /// Makes the depths `plans` draw with that are not there yet (#480),
    /// and leaves out those that cannot be made: how many stills then move
    /// without theirs. `None` when it stops here, to go on later or not.
    pub(crate) fn ready<'a>(
        &self,
        project: VideoProjectId,
        plans: impl IntoIterator<Item = &'a mut RenderPlan>,
        cx: &mut JobContext,
    ) -> Option<usize> {
        let mut loaded = LoadedDepth::default();
        let mut left_out = BTreeSet::new();
        for clip in plans.into_iter().flat_map(|plan| &mut plan.video) {
            let ClipSource::Still(still) = &clip.source else {
                continue;
            };
            let Some(still) = still.file_name().and_then(OsStr::to_str) else {
                continue;
            };
            if clip.depth.is_none() || self.exists(project, still) {
                continue;
            }
            if !left_out.contains(still) {
                if cx.should_stop() {
                    return None;
                }
                let Some(_analyzing) = self.local_models.analyze() else {
                    cx.defer(bardo_domain::now() + CUT_WAIT);
                    return None;
                };
                match self.make(project, still, &mut loaded) {
                    Ok(()) => continue,
                    Err(failure) => {
                        let detail = failure.detail;
                        tracing::warn!(still, detail, "a still is rendered without its depth");
                        left_out.insert(still.to_owned());
                    }
                }
            }
            clip.depth = None;
        }
        Some(left_out.len())
    }

    pub(crate) fn exists(&self, project: VideoProjectId, still: &str) -> bool {
        self.files.exists(project, &depth_name(still))
    }

    /// Makes the depth of `still` and keeps it beside it, unless another
    /// did meanwhile.
    pub(crate) fn make(
        &self,
        project: VideoProjectId,
        still: &str,
        loaded: &mut LoadedDepth,
    ) -> Result<(), DepthFailure> {
        let _turn = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        if self.exists(project, still) {
            return Ok(());
        }
        if !self.files.exists(project, still) {
            return Err(DepthFailure::new(
                MediaTrouble::FileGone,
                "the file is missing from the project folder",
            ));
        }
        let picture = self
            .media
            .whole_still(&self.files.path(project, still))
            .map_err(unreadable)?;
        let tall = picture.height > picture.width;
        let slot = if tall {
            &mut loaded.tall
        } else {
            &mut loaded.wide
        };
        let (model, fresh) = match slot {
            Some(loaded) => loaded,
            None => {
                let model = self.vision.still_depth(tall).map_err(not_run)?;
                let fresh = model.snapshot();
                slot.insert((model, fresh))
            }
        };
        // Each still is a picture of its own: nothing carries over from the
        // one before it, as it would between a take's frames.
        let map = model
            .restore(fresh)
            .and_then(|()| model.push(&picture))
            .map_err(not_run)?
            .pop()
            .ok_or_else(|| not_run("the depth model gave no depth"))?;
        let depth = StillDepth::of(&map, (picture.width, picture.height))
            .ok_or_else(|| not_run("the depth model gave no depth"))?;
        let png = depth_png(&depth).map_err(unreadable)?;
        self.files
            .write(project, &depth_name(still), &png)
            .map_err(unreadable)
    }
}

/// Why a still has no depth: what a screen says of it, and the words of
/// what failed.
#[derive(Debug)]
pub(crate) struct DepthFailure {
    pub(crate) trouble: MediaTrouble,
    pub(crate) detail: String,
}

impl DepthFailure {
    fn new(trouble: MediaTrouble, detail: impl ToString) -> Self {
        Self {
            trouble,
            detail: detail.to_string(),
        }
    }
}

fn unreadable(error: impl ToString) -> DepthFailure {
    DepthFailure::new(MediaTrouble::Unreadable, error)
}

fn not_run(error: impl ToString) -> DepthFailure {
    DepthFailure::new(MediaTrouble::VisionModels, error)
}

pub(crate) struct StillDepthHandler {
    pub(crate) maker: DepthMaker,
}

impl JobHandler for StillDepthHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let payload: DepthsPayload = parse(payload)?;
        let project: VideoProjectId = id(&payload.project)?;
        let total = payload.stills.len() as u64;
        let mut loaded = LoadedDepth::default();
        let mut failed = Vec::new();
        for (done, still) in (1..).zip(&payload.stills) {
            if cx.should_stop() {
                return Ok(());
            }
            if !self.maker.exists(project, still) {
                // Between stills a cut may take its turn.
                let Some(_analyzing) = self.maker.local_models.analyze() else {
                    cx.defer(bardo_domain::now() + CUT_WAIT);
                    return Ok(());
                };
                if let Err(DepthFailure { trouble, detail }) =
                    self.maker.make(project, still, &mut loaded)
                {
                    tracing::warn!(still, detail, "could not read a still's depth");
                    failed.push(ProxyFailure {
                        file: still.clone(),
                        detail,
                        trouble,
                    });
                }
            }
            cx.report_progress(Progress::of(done, total));
        }
        // A model that is not there or did not run is no file's fault.
        let kind = if (failed.iter()).any(|failure| failure.trouble == MediaTrouble::VisionModels) {
            JobFailureKind::VisionModels
        } else {
            JobFailureKind::Media
        };
        let summary = failed
            .iter()
            .map(|failure| format!("{}: {}", failure.file, failure.detail))
            .collect::<Vec<_>>()
            .join(" | ");
        cx.save_checkpoint(
            to_json(&ProxiesCheckpoint { failed }),
            Progress::of(total, total),
        )
        .map_err(|error| JobFailure::unexpected(error.to_string()))?;
        if summary.is_empty() {
            Ok(())
        } else {
            Err(JobFailure::new(kind, summary))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;
    use std::time::Instant;

    use bardo_domain::{
        ChannelDetails, ChannelDraft, JobId, JobKind, JobState, MotionDefault, MotionPattern,
        MotionStrength, ScenePlan, VideoProject,
    };

    use super::*;
    use crate::scenes::tests::{Harness, done, wait_done};
    use crate::{Bardo, BudgetConsent, ClipDepth, EditAction, Editor, EditorError};

    const PATIENCE: Duration = Duration::from_secs(10);

    /// A drawn project whose channel moves stills, with depth or without.
    fn moving(h: &Harness, app: &Bardo, depth: bool) -> (VideoProject, ScenePlan) {
        let (project, plan) = h.drawn_project(app);
        let mut channel = app.channels.get(project.channel.unwrap()).unwrap().unwrap();
        channel.details = ChannelDetails::validate(ChannelDraft {
            motion: MotionDefault::new(MotionPattern::Varied, MotionStrength::Medium)
                .with_depth(depth),
            ..ChannelDraft::from(&channel.details)
        })
        .unwrap();
        app.channels.save(&channel).unwrap();
        (project, plan)
    }

    /// Refreshes until neither the previews nor the depths are being made.
    fn settle(app: &Bardo, editor: &mut Editor) {
        let deadline = Instant::now() + PATIENCE;
        loop {
            app.refresh_editor(editor).unwrap();
            if !editor.view().is_building() && !editor.view().is_reading_depth() {
                return;
            }
            assert!(Instant::now() < deadline, "the depths never settled");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn wait_for(what: &str, mut there: impl FnMut() -> bool) {
        let deadline = Instant::now() + PATIENCE;
        while !there() {
            assert!(Instant::now() < deadline, "{what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn depth_jobs(app: &Bardo) -> Vec<JobId> {
        app.jobs()
            .iter()
            .filter(|job| job.kind() == JobKind::StillDepth)
            .map(|job| job.id())
            .collect()
    }

    fn read(h: &Harness) -> usize {
        h.vision.seen.stills_read.load(Ordering::SeqCst) as usize
    }

    #[test]
    fn a_still_is_read_once_and_a_new_picture_is_read_again() {
        let h = Harness::new();
        let app = h.start();
        let (project, plan) = moving(&h, &app, true);
        h.vision.seen.hold.store(true, Ordering::SeqCst);
        let mut editor = app.open_editor(project.id).unwrap();
        let clips = plan.scenes().len();
        assert_eq!(editor.view().depths(), (clips, 0));
        assert_eq!(editor.view().clips[0].depth, Some(ClipDepth::Reading));
        // The preview does not wait for it: the still moves without.
        wait_for("the previews are built", || {
            app.refresh_editor(&mut editor).unwrap();
            !editor.view().is_building()
        });
        let preview = editor.preview_plan().unwrap();
        assert!(preview.video[0].motion.is_some());
        assert_eq!(preview.video[0].depth, None);
        app.refresh_editor(&mut editor).unwrap();
        assert_eq!(depth_jobs(&app).len(), 1, "one job, while it runs");

        h.vision.seen.hold.store(false, Ordering::SeqCst);
        settle(&app, &mut editor);
        assert_eq!(editor.view().depths(), (clips, clips));
        assert_eq!(read(&h), clips);
        let preview = editor.preview_plan().unwrap();
        for (clip, scene) in preview.video.iter().zip(plan.scenes()) {
            let still = &scene.image().unwrap().file;
            assert!(h.files.exists(project.id, &depth_name(still)));
            assert!(clip.depth.as_ref().unwrap().ends_with(depth_name(still)));
        }

        // A second clip of the same still, another strength and opening
        // again read nothing.
        editor.seek(Duration::from_millis(500));
        app.edit(
            &mut editor,
            EditAction::SplitAtPlayhead {
                reach: Duration::ZERO,
            },
        )
        .unwrap();
        let strong = editor.view().timeline.as_ref().unwrap().video()[0]
            .motion
            .unwrap()
            .with_strength(MotionStrength::Strong);
        app.edit(
            &mut editor,
            EditAction::SetMotion {
                index: 0,
                motion: Some(strong),
            },
        )
        .unwrap();
        settle(&app, &mut editor);
        settle(&app, &mut app.open_editor(project.id).unwrap());
        assert_eq!((depth_jobs(&app).len(), read(&h)), (1, clips));

        // A new picture is a still of its own, and the old one's depth goes
        // with it.
        let old = plan.scenes()[0].image().unwrap().file.clone();
        done(
            &app,
            app.regenerate_scene_image(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        app.accept_scene_image(project.id, 0).unwrap();
        settle(&app, &mut editor);
        assert_eq!(editor.view().clips[0].depth, Some(ClipDepth::Ready));
        assert_eq!((depth_jobs(&app).len(), read(&h)), (2, clips + 1));
        assert!(!h.files.exists(project.id, &depth_name(&old)));
    }

    #[test]
    fn a_channel_without_depth_reads_nothing_until_a_still_asks() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = moving(&h, &app, false);
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        assert_eq!(editor.view().depths(), (0, 0));
        assert!(depth_jobs(&app).is_empty());

        let motion = editor.view().timeline.as_ref().unwrap().video()[1].motion;
        let motion = motion.map(|motion| motion.with_depth(true));
        assert!(motion.is_some());
        app.edit(&mut editor, EditAction::SetMotion { index: 1, motion })
            .unwrap();
        // The edit itself starts it: nothing else refreshes the screen.
        assert_eq!(depth_jobs(&app).len(), 1);
        assert!(editor.view().depth_job.is_some());
        settle(&app, &mut editor);
        assert_eq!(editor.view().clips[1].depth, Some(ClipDepth::Ready));
        assert_eq!(read(&h), 1);
    }

    #[test]
    fn a_still_that_fails_leaves_the_others_and_waits_for_a_retry() {
        let h = Harness::new();
        let app = h.start();
        let (project, plan) = moving(&h, &app, true);
        h.vision.seen.still_fails.store(1, Ordering::SeqCst);
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        let clips = plan.scenes().len();
        let job = editor.view().depth_job.clone().unwrap();
        assert_eq!(job.state(), JobState::Failed);
        assert!(matches!(
            &editor.view().clips[0].depth,
            Some(ClipDepth::Failed(reason)) if reason.contains("no output")
        ));
        assert_eq!(editor.view().depths(), (clips, clips - 1));
        assert!(editor.can_play());
        assert!(editor.view().has_failed_depth());
        // Turned off, nothing is left to try again.
        app.edit(&mut editor, EditAction::MotionEverywhere(None))
            .unwrap();
        assert!(!editor.view().has_failed_depth());
        app.edit(&mut editor, EditAction::Undo).unwrap();

        app.refresh_editor(&mut editor).unwrap();
        assert_eq!(depth_jobs(&app).len(), 1, "not tried again by itself");
        app.retry_depths(&mut editor).unwrap();
        settle(&app, &mut editor);
        assert_eq!(editor.view().depths(), (clips, clips));
        assert_eq!(read(&h), clips, "only the one that failed");
        assert!(matches!(
            app.retry_depths(&mut editor),
            Err(EditorError::NothingToRetry)
        ));
    }

    /// The job names what went wrong: the model, or the file (#1019).
    #[test]
    fn a_model_that_does_not_run_is_not_blamed_on_the_file() {
        let h = Harness::new();
        let app = h.start();
        let (project, plan) = moving(&h, &app, true);
        h.vision.seen.still_fails.store(1, Ordering::SeqCst);
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        let why = |editor: &Editor| {
            let job = editor.view().depth_job.clone().unwrap();
            assert_eq!(job.state(), JobState::Failed);
            job.failure().unwrap().kind
        };
        assert_eq!(why(&editor), JobFailureKind::VisionModels);

        let still = plan.scenes()[0].image().unwrap().file.clone();
        h.media.failing.lock().unwrap().push(still);
        app.retry_depths(&mut editor).unwrap();
        settle(&app, &mut editor);
        assert_eq!(why(&editor), JobFailureKind::Media);
    }

    #[test]
    fn a_cancelled_job_keeps_what_it_read_and_goes_on_from_there() {
        let h = Harness::new();
        let app = h.start();
        let (project, plan) = moving(&h, &app, true);
        h.vision.seen.hold.store(true, Ordering::SeqCst);
        let mut editor = app.open_editor(project.id).unwrap();
        let job = editor.view().depth_job.clone().unwrap().id();
        let seen = &h.vision.seen;
        wait_for("the first still is read", || {
            seen.holding.load(Ordering::SeqCst) == 1
        });
        app.cancel_job(job).unwrap();
        seen.hold.store(false, Ordering::SeqCst);
        assert_eq!(wait_done(&app, job).state(), JobState::Cancelled);

        // The still it was at is kept; the rest wait for the user.
        let first = depth_name(&plan.scenes()[0].image().unwrap().file);
        wait_for("the first still is kept", || {
            h.files.exists(project.id, &first)
        });
        settle(&app, &mut editor);
        let clips = plan.scenes().len();
        assert_eq!(read(&h), 1);
        assert_eq!(editor.view().depths(), (clips, 1));
        assert_eq!(editor.view().clips[1].depth, Some(ClipDepth::Cancelled));
        assert_eq!(depth_jobs(&app).len(), 1);
        app.retry_depths(&mut editor).unwrap();
        settle(&app, &mut editor);
        assert_eq!(editor.view().depths(), (clips, clips));
        assert_eq!(read(&h), clips);
    }

    #[test]
    fn a_job_the_app_closed_on_resumes_with_the_stills_that_are_missing() {
        let h = Harness::new();
        let app = h.start();
        let (project, plan) = moving(&h, &app, true);
        h.vision.seen.hold.store(true, Ordering::SeqCst);
        let editor = app.open_editor(project.id).unwrap();
        let job = editor.view().depth_job.clone().unwrap().id();
        let seen = std::sync::Arc::clone(&h.vision.seen);
        wait_for("the first still is read", || {
            seen.holding.load(Ordering::SeqCst) == 1
        });
        drop(editor);
        let free = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            seen.hold.store(false, Ordering::SeqCst);
        });
        drop(app);
        free.join().unwrap();

        let app = h.start();
        done(&app, job);
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        let clips = plan.scenes().len();
        assert_eq!(editor.view().depths(), (clips, clips));
        assert_eq!((depth_jobs(&app).len(), read(&h)), (1, clips));
    }

    #[test]
    fn the_reading_waits_while_a_product_is_cut_out() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = moving(&h, &app, true);
        let cutting = app.local_models.cut().unwrap();
        let mut editor = app.open_editor(project.id).unwrap();
        let job = editor.view().depth_job.clone().unwrap().id();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(read(&h), 0);
        drop(cutting);
        assert_eq!(wait_done(&app, job).state(), JobState::Done);
        settle(&app, &mut editor);
        assert_eq!(editor.view().clips[0].depth, Some(ClipDepth::Ready));
    }
}
