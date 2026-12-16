//! Motion guides drawn in the job queue (#622, docs/spec/motion-guides.md,
//! ADR-0062): a checked guide, drawn by the guide renderer the job names
//! into the project's folder as a contact sheet (PNG) and a silent MP4 at
//! the video's frame size. Free: no key, budget or consent. A job never
//! changes renderer: one that is not on this computer fails the job with
//! that reason. A stopped or failed job leaves neither file; one picked up again after
//! the app closed starts over, unless both files are already there.

use std::collections::BTreeMap;
use std::sync::Arc;

use bardo_domain::{
    FrameShape, GuidePass, GuideRendererId, Job, JobFailure, JobFailureKind, JobId, JobKind,
    MotionGuide, MotionGuideError, ProjectFiles, VideoProjectId,
};
use bardo_media::MediaEngine;
use bardo_media::cpp_guide::CppGuide;
use bardo_media::ffmpeg::Monitor;
use bardo_media::motion_guide::{
    GuideDevice, GuideError, GuideRenderer, RustGuide, check_guide_size, contact_sheet,
    export_guide,
};
use serde::{Deserialize, Serialize};

use crate::jobs::{JobContext, JobHandler};
use crate::{AppError, Bardo};

/// The guide renderers on this computer, by id. A renderer missing here
/// reads as unavailable; none stands in for another.
#[derive(Clone, Default)]
pub(crate) struct GuideRenderers(BTreeMap<GuideRendererId, Arc<dyn GuideRenderer>>);

impl GuideRenderers {
    /// The renderers Bardo ships: the Rust port, part of its own binary,
    /// and the C++ engine (#623) when its sidecar is beside Bardo. Without
    /// the sidecar the C++ renderer reads as unavailable.
    pub(crate) fn built_in() -> Self {
        let renderers = Self::default().with(GuideRendererId::Rust, Arc::new(RustGuide::new()));
        match CppGuide::locate() {
            Ok(cpp) => renderers.with(GuideRendererId::Cpp, Arc::new(cpp)),
            Err(_) => renderers,
        }
    }

    pub(crate) fn with(mut self, id: GuideRendererId, renderer: Arc<dyn GuideRenderer>) -> Self {
        self.0.insert(id, renderer);
        self
    }

    /// Whether `id` is on this computer.
    pub(crate) fn has(&self, id: GuideRendererId) -> bool {
        self.0.contains_key(&id)
    }

    fn get(&self, id: GuideRendererId) -> Option<&Arc<dyn GuideRenderer>> {
        self.0.get(&id)
    }
}

/// What a motion guide job draws, and into which files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GuidePayload {
    pub(crate) project: String,
    /// The guide as written (checked again before it is drawn).
    pub(crate) guide: String,
    pub(crate) pass: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) renderer: String,
    /// The MP4's name in the project folder.
    pub(crate) file: String,
    /// The contact sheet's name in the project folder.
    pub(crate) sheet: String,
}

impl GuidePayload {
    fn parse(payload: &str) -> Result<Self, JobFailure> {
        serde_json::from_str(payload).map_err(|error| JobFailure::unexpected(error.to_string()))
    }
}

/// A motion guide queued: its job and the files it writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideOrder {
    pub job: JobId,
    pub size: (u32, u32),
    /// The MP4, in the project folder once the job succeeds.
    pub file: String,
    /// The contact sheet (PNG), in the project folder once the job
    /// succeeds.
    pub sheet: String,
}

/// Why a motion guide was not queued.
#[derive(Debug, thiserror::Error)]
pub enum GuideOrderError {
    /// The guide does not pass the format's checks.
    #[error(transparent)]
    Guide(#[from] MotionGuideError),
    /// The user turned this renderer off in Settings › Motion guides
    /// (#624): nothing is drawn with it, and none stands in.
    #[error("the {} motion guide renderer is off", .0.code())]
    Off(GuideRendererId),
    #[error(transparent)]
    App(#[from] AppError),
}

impl From<bardo_domain::RepositoryError> for GuideOrderError {
    fn from(error: bardo_domain::RepositoryError) -> Self {
        Self::App(error.into())
    }
}

impl Bardo {
    /// Queues `guide` (the format's JSON) to be drawn with `renderer` at
    /// `shape`'s frame size into `project`'s folder: a contact sheet, then
    /// the guide pass as a silent MP4. Refused when the guide does not
    /// pass its checks, or when the user turned `renderer` off.
    pub fn draw_motion_guide(
        &self,
        project: VideoProjectId,
        guide: &str,
        shape: FrameShape,
        renderer: GuideRendererId,
    ) -> Result<GuideOrder, GuideOrderError> {
        if !self.profile.guide_renderers.is_on(renderer) {
            return Err(GuideOrderError::Off(renderer));
        }
        MotionGuide::parse(guide)?;
        let (width, height) = shape.size();
        let stem = uuid::Uuid::new_v4();
        let payload = GuidePayload {
            project: project.to_string(),
            guide: guide.to_owned(),
            pass: GuidePass::Guide.code().to_owned(),
            width,
            height,
            renderer: renderer.code().to_owned(),
            file: format!("guide-{stem}.mp4"),
            sheet: format!("guide-{stem}-sheet.png"),
        };
        let job = Job::new(
            self.profile.id,
            JobKind::MotionGuide,
            serde_json::to_string(&payload).expect("a payload serializes"),
        );
        let job = self.jobs.enqueue(job)?;
        Ok(GuideOrder {
            job,
            size: (width, height),
            file: payload.file,
            sheet: payload.sheet,
        })
    }
}

/// How a motion guide job ended, short of failing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Drawn {
    /// Drawn on this device.
    By(GuideDevice),
    /// Both files were there already: a job picked up again after it
    /// finished drawing.
    Already,
    /// Stopped on request: no MP4.
    Stopped,
}

/// Runs motion guide jobs.
pub(crate) struct MotionGuideHandler {
    pub(crate) files: Arc<dyn ProjectFiles>,
    pub(crate) media: Arc<dyn MediaEngine>,
    pub(crate) renderers: GuideRenderers,
}

/// Tells the job how far the guide is and asks it whether to stop: the
/// contact sheet is the first 5 %, the MP4 the rest.
struct JobMonitor<'a> {
    cx: Option<&'a JobContext>,
    from: f32,
    share: f32,
}

impl Monitor for JobMonitor<'_> {
    fn should_stop(&self) -> bool {
        self.cx.is_some_and(JobContext::should_stop)
    }

    fn progress(&self, fraction: f32) {
        if let Some(cx) = self.cx {
            let done = self.from + self.share * fraction.clamp(0.0, 1.0);
            cx.report_progress(bardo_domain::Progress::of((done * 1000.0) as u64, 1000));
        }
    }
}

impl JobHandler for MotionGuideHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        self.draw(&GuidePayload::parse(payload)?, Some(cx))
            .map(|_| ())
    }
}

impl MotionGuideHandler {
    /// Draws `payload`'s guide.
    pub(crate) fn draw(
        &self,
        payload: &GuidePayload,
        cx: Option<&JobContext>,
    ) -> Result<Drawn, JobFailure> {
        let project = VideoProjectId::from(
            uuid::Uuid::parse_str(&payload.project)
                .map_err(|error| JobFailure::unexpected(error.to_string()))?,
        );
        let refused = |reason: String| JobFailure::new(JobFailureKind::Media, reason);
        let guide = MotionGuide::parse(&payload.guide)
            .map_err(|error| refused(format!("the motion guide is not valid: {error}")))?;
        let pass = GuidePass::from_code(&payload.pass)
            .ok_or_else(|| JobFailure::unexpected(format!("no pass {}", payload.pass)))?;
        let id = GuideRendererId::from_code(&payload.renderer)
            .ok_or_else(|| JobFailure::unexpected(format!("no renderer {}", payload.renderer)))?;
        let size = (payload.width, payload.height);
        check_guide_size(size.0, size.1).map_err(|error| refused(error.to_string()))?;
        if self.files.exists(project, &payload.file) && self.files.exists(project, &payload.sheet) {
            // Finished before the app closed: nothing to draw again.
            return Ok(Drawn::Already);
        }
        let renderer = self.renderers.get(id).ok_or_else(|| {
            JobFailure::new(
                JobFailureKind::Media,
                format!("the {} guide renderer is not on this computer", id.code()),
            )
        })?;
        let failed = |error: GuideError| {
            JobFailure::new(
                JobFailureKind::Media,
                format!("the motion guide was not drawn: {error}"),
            )
        };
        let sheet_monitor = JobMonitor {
            cx,
            from: 0.0,
            share: 0.05,
        };
        let sheet = match contact_sheet(renderer.as_ref(), &guide, pass, size, &sheet_monitor) {
            Ok(sheet) => sheet,
            Err(GuideError::Cancelled) => return Ok(Drawn::Stopped),
            Err(error) => return Err(failed(error)),
        };
        let png = sheet.png().map_err(failed)?;
        self.files
            .write(project, &payload.sheet, &png)
            .map_err(|error| JobFailure::new(JobFailureKind::Files, error.to_string()))?;
        let destination = self.files.path(project, &payload.file);
        let monitor = JobMonitor {
            cx,
            from: 0.05,
            share: 0.95,
        };
        let drawn = export_guide(
            renderer.as_ref(),
            self.media.as_ref(),
            &guide,
            pass,
            size,
            &destination,
            &monitor,
        );
        if drawn.is_err() {
            // A guide is its sheet and its MP4: neither stays alone.
            let _ = self.files.remove(project, &payload.sheet);
        }
        match drawn {
            Ok(device) => Ok(Drawn::By(device)),
            Err(GuideError::Cancelled) => Ok(Drawn::Stopped),
            Err(error) => Err(failed(error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use bardo_domain::JobState;
    use bardo_storage::MemoryProjectFiles;

    use super::*;

    #[test]
    fn the_cpp_renderer_is_offered_only_where_its_sidecar_is() {
        let renderers = GuideRenderers::built_in();
        assert!(renderers.has(GuideRendererId::Rust));
        assert_eq!(
            renderers.has(GuideRendererId::Cpp),
            bardo_media::cpp_guide::CppGuide::locate().is_ok(),
            "without the sidecar the C++ renderer reads as unavailable"
        );
    }
    use crate::editor::testing::FakeMedia;
    use crate::narrations::tests::{Harness, project};

    const STARTER: &str = include_str!("../../domain/src/motion_guide/scenes/starter.json");

    struct Setup {
        files: Arc<MemoryProjectFiles>,
        media: Arc<FakeMedia>,
        handler: MotionGuideHandler,
    }

    fn setup(renderers: GuideRenderers) -> Setup {
        let files = Arc::new(MemoryProjectFiles::default());
        let media = Arc::new(FakeMedia::writing_to(Arc::clone(&files)));
        let handler = MotionGuideHandler {
            files: Arc::clone(&files) as _,
            media: Arc::clone(&media) as _,
            renderers,
        };
        Setup {
            files,
            media,
            handler,
        }
    }

    fn payload(
        project: VideoProjectId,
        size: (u32, u32),
        renderer: GuideRendererId,
    ) -> GuidePayload {
        GuidePayload {
            project: project.to_string(),
            guide: STARTER.to_owned(),
            pass: "guide".into(),
            width: size.0,
            height: size.1,
            renderer: renderer.code().into(),
            file: "guide.mp4".into(),
            sheet: "guide-sheet.png".into(),
        }
    }

    /// Waits for job `id` to end: a whole guide at the video's size, on
    /// whatever this machine has, may take a while in a debug build.
    fn finished(app: &Bardo, id: JobId) -> Job {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
        loop {
            if let Some(job) = app
                .jobs()
                .into_iter()
                .find(|j| j.id() == id && !j.state().is_active())
            {
                return job;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "job {id} never finished"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// The processor path: the same on every machine the tests run on.
    fn processor() -> GuideRenderers {
        GuideRenderers::default().with(
            GuideRendererId::Rust,
            Arc::new(RustGuide::processor().with_threads(2)),
        )
    }

    #[test]
    fn a_guide_is_drawn_at_its_size_and_rate_with_its_sheet() {
        let s = setup(processor());
        let project = VideoProjectId::new();
        let drawn = s
            .handler
            .draw(&payload(project, (180, 320), GuideRendererId::Rust), None)
            .unwrap();
        assert_eq!(drawn, Drawn::By(GuideDevice::Cpu));
        let calls = s.media.guides.lock().unwrap().clone();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].size, (180, 320));
        assert_eq!(calls[0].fps, 24);
        assert_eq!(calls[0].frames, 96);
        assert!(s.files.exists(project, "guide.mp4"));
        let png = s.files.read(project, "guide-sheet.png").unwrap();
        let sheet = image::load_from_memory(&png).unwrap();
        // The starter's two shots, side by side, each 180 × 320.
        assert_eq!((sheet.width(), sheet.height()), (360, 320));
    }

    #[test]
    fn a_job_picked_up_after_it_finished_draws_nothing_again() {
        let s = setup(processor());
        let project = VideoProjectId::new();
        let order = payload(project, (320, 180), GuideRendererId::Rust);
        s.handler.draw(&order, None).unwrap();
        assert_eq!(s.handler.draw(&order, None).unwrap(), Drawn::Already);
        assert_eq!(s.media.guides.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_renderer_not_on_this_computer_fails_without_another_standing_in() {
        let s = setup(processor());
        let project = VideoProjectId::new();
        let error = s
            .handler
            .draw(&payload(project, (1920, 1080), GuideRendererId::Cpp), None)
            .unwrap_err();
        assert_eq!(error.kind, JobFailureKind::Media);
        assert!(error.detail.contains("cpp"), "{}", error.detail);
        assert!(s.media.guides.lock().unwrap().is_empty());
        assert!(!s.files.exists(project, "guide-sheet.png"));
    }

    #[test]
    fn a_guide_that_fails_its_checks_or_a_size_past_the_limits_is_refused() {
        let s = setup(processor());
        let project = VideoProjectId::new();
        let mut bad = payload(project, (320, 180), GuideRendererId::Rust);
        bad.guide = STARTER.replace("\"fps\": 24", "\"fps\": 0");
        assert_ne!(bad.guide, STARTER);
        assert!(s.handler.draw(&bad, None).is_err());
        let big = payload(project, (8192, 1080), GuideRendererId::Rust);
        let error = s.handler.draw(&big, None).unwrap_err();
        assert!(error.detail.contains("4096"), "{}", error.detail);
        assert!(s.media.guides.lock().unwrap().is_empty());
    }

    #[test]
    fn a_guide_is_queued_drawn_and_can_be_stopped() {
        let h = Harness::new();
        let app = h.start();
        let project = project(&app).id;
        assert!(matches!(
            app.draw_motion_guide(project, "{}", FrameShape::Vertical, GuideRendererId::Rust),
            Err(GuideOrderError::Guide(_))
        ));
        let order = app
            .draw_motion_guide(
                project,
                STARTER,
                FrameShape::Vertical,
                GuideRendererId::Rust,
            )
            .unwrap();
        assert_eq!(order.size, (1080, 1920));
        let job = finished(&app, order.job);
        assert_eq!(job.state(), JobState::Done, "{:?}", job.failure());
        assert_eq!(job.kind(), JobKind::MotionGuide);
        assert!(h.files.exists(project, &order.sheet));
        let calls = h.media.guides.lock().unwrap().clone();
        assert_eq!(
            calls.last().map(|c| (c.size, c.frames)),
            Some(((1080, 1920), 96))
        );

        // Held at the encoder, then cancelled: no MP4 is kept.
        h.media.composed_hold.store(true, Ordering::SeqCst);
        let held = app
            .draw_motion_guide(
                project,
                STARTER,
                FrameShape::Landscape,
                GuideRendererId::Rust,
            )
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !app
            .jobs()
            .iter()
            .any(|j| j.id() == held.job && j.state() == JobState::Running)
        {
            assert!(std::time::Instant::now() < deadline, "never started");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        app.cancel_job(held.job).unwrap();
        h.media.composed_hold.store(false, Ordering::SeqCst);
        let job = finished(&app, held.job);
        assert_eq!(job.state(), JobState::Cancelled);
        assert!(!h.files.exists(project, &held.file));
        assert!(!h.files.exists(project, &held.sheet));
    }
}
