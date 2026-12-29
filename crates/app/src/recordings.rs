//! What the Capture stage plays (#972): the recording the takes are cut
//! from, picture and sound, from a light copy of it. A phone's recording
//! may be 4K and minutes long, too heavy to be gone through as it is.

use std::sync::Arc;
use std::time::Duration;

use bardo_domain::{
    AspectRatio, Capture, Job, JobKind, JobState, RepositoryError, Take, VideoProjectId,
};
use bardo_media::ffmpeg::FrameSize;

use crate::control_videos::file_plan;
use crate::proxies::{ProxiesPayload, ProxyKind, ProxyOrder, proxy_name};
use crate::scenes::to_json;
use crate::{Bardo, Film, FilmOf, StageVideo};

/// The lines of the light copy: a player decodes no more.
const LINES: u32 = 540;

/// The moment of `take` its picture in a list shows: its middle, where the
/// user is speaking.
pub fn take_moment(take: &Take) -> Duration {
    take.start + take.length() / 2
}

/// How large the pictures of a recording of `width` by `height` are asked
/// for: its own shape, with even sides.
fn picture_size(width: u32, height: u32) -> FrameSize {
    let across = u64::from(LINES) * u64::from(width) / u64::from(height.max(1));
    FrameSize::new(((across as u32) & !1).max(2), LINES)
}

impl Bardo {
    /// The latest proxies job of `project`: the one that reads `capture`'s
    /// recording, or the editor's with `None`. Neither speaks for the
    /// other's files.
    pub(crate) fn latest_proxies_job(
        &self,
        project: VideoProjectId,
        capture: Option<&Capture>,
    ) -> Option<Job> {
        let project = project.to_string();
        let capture = capture.map(|capture| capture.id.to_string());
        self.jobs().into_iter().rev().find(|job| {
            job.kind() == JobKind::Proxies
                && serde_json::from_str::<ProxiesPayload>(job.payload())
                    .is_ok_and(|of| of.project == project && of.capture == capture)
        })
    }

    pub(crate) fn recording_job(&self, capture: &Capture) -> Option<Job> {
        self.latest_proxies_job(capture.project, Some(capture))
    }

    /// What the Capture stage plays of `capture`. Its light copy is queued
    /// when it is missing, unless a render is at work. One that could not
    /// be made leaves the recording itself to be played.
    pub fn recording_video(&self, capture: &Capture) -> Result<StageVideo, RepositoryError> {
        let has = |file: &str| self.files.exists(capture.project, file);
        let file = &capture.video_file;
        if !has(file) {
            return Ok(StageVideo::RecordingGone);
        }
        let copy = proxy_name(file, ProxyKind::Clip);
        if has(&copy) {
            return Ok(self.recording_film(capture, &copy));
        }
        let heard = usize::from(has(&proxy_name(file, ProxyKind::Audio)));
        let preparing = StageVideo::Preparing {
            ready: heard,
            total: 2,
        };
        match self.recording_job(capture).map(|job| job.state()) {
            Some(state) if state.is_active() => Ok(preparing),
            Some(JobState::Cancelled) => Ok(StageVideo::Stopped),
            Some(JobState::Failed) => Ok(self.recording_film(capture, file)),
            _ if self.is_rendering() => Ok(StageVideo::AfterRender),
            _ => {
                self.queue_recording(capture)?;
                Ok(preparing)
            }
        }
    }

    /// Makes the light copy of `capture`'s recording that was cancelled.
    pub fn get_recording_ready(&self, capture: &Capture) -> Result<(), RepositoryError> {
        let job = self.recording_job(capture);
        if job.is_some_and(|job| job.state().is_active()) {
            return Ok(());
        }
        self.queue_recording(capture)
    }

    fn queue_recording(&self, capture: &Capture) -> Result<(), RepositoryError> {
        // Its wave first: it is there in a moment.
        let files = [ProxyKind::Audio, ProxyKind::Clip].map(|kind| ProxyOrder {
            file: capture.video_file.clone(),
            kind,
        });
        let payload = to_json(&ProxiesPayload {
            project: capture.project.to_string(),
            files: files.into(),
            capture: Some(capture.id.to_string()),
        });
        self.jobs
            .enqueue(Job::new(self.profile.id, JobKind::Proxies, payload))?;
        Ok(())
    }

    /// `capture`'s recording as `file` of its folder has it.
    fn recording_film(&self, capture: &Capture, file: &str) -> StageVideo {
        let path = self.files.path(capture.project, file);
        let video = &capture.video;
        StageVideo::Film(Arc::new(Film {
            of: FilmOf::Recording,
            aspect: if video.width > video.height {
                AspectRatio::Landscape
            } else {
                AspectRatio::Vertical
            },
            duration: video.duration,
            offline: Vec::new(),
            project: capture.project,
            plan: file_plan(&path, video.duration, path.clone(), video.duration),
            size: picture_size(video.width, video.height),
            file: Some(capture.video_file.clone()),
        }))
    }

    /// Where `capture`'s recording is, for the pictures of its takes.
    pub fn recording_path(&self, capture: &Capture) -> Option<std::path::PathBuf> {
        (self.files.exists(capture.project, &capture.video_file))
            .then(|| self.files.path(capture.project, &capture.video_file))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use bardo_domain::CaptureRepository as _;

    use super::*;
    use crate::captures::tests::{Setup, setup};
    use crate::narrations::tests::{project, wait_done};
    use crate::{BudgetConsent, CaptureVoiceChoice, PicturesConsent};

    fn recorded(s: &Setup, size: (u32, u32)) -> Capture {
        let project = project(&s.app);
        s.imported_at(project.id, CaptureVoiceChoice::Persona, size)
            .1
    }

    /// The jobs that make light copies of recordings.
    fn jobs(s: &Setup) -> Vec<Job> {
        let mut jobs = s.app.jobs();
        jobs.retain(|job| job.kind() == JobKind::Proxies && job.payload().contains("\"capture\""));
        jobs
    }

    fn played(s: &Setup, capture: &Capture) -> StageVideo {
        s.app.recording_video(capture).unwrap()
    }

    fn file_of(video: &StageVideo) -> String {
        let StageVideo::Film(film) = video else {
            panic!("nothing to play: {video:?}");
        };
        format!("{:?}", film.plan)
    }

    fn left_of(s: &Setup, capture: &Capture) -> Vec<String> {
        let recording = s.h.files.path(capture.project, &capture.video_file);
        let name = recording.file_stem().unwrap().to_str().unwrap();
        let folder = std::fs::read_dir(recording.parent().unwrap()).unwrap();
        folder
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .filter(|file| file.contains(name))
            .collect()
    }

    #[test]
    fn a_recording_plays_from_a_light_copy_made_once() {
        let s = setup(13);
        let capture = recorded(&s, (1080, 1920));
        assert!(jobs(&s).is_empty());
        s.h.media.hold.store(true, Ordering::SeqCst);
        for _ in 0..3 {
            let preparing = played(&s, &capture);
            assert!(matches!(preparing, StageVideo::Preparing { total: 2, .. }));
        }
        assert_eq!(jobs(&s).len(), 1);
        s.h.media.hold.store(false, Ordering::SeqCst);
        wait_done(&s.app, jobs(&s)[0].id());

        let video = played(&s, &capture);
        let copy = proxy_name(&capture.video_file, ProxyKind::Clip);
        assert!(file_of(&video).contains(&copy), "{video:?}");
        let StageVideo::Film(film) = &video else {
            unreachable!()
        };
        assert_eq!(film.of, FilmOf::Recording);
        assert_eq!(film.duration, capture.video.duration);
        // Its own shape, whatever the networks' are, on even sides.
        assert_eq!((film.size.width, film.size.height), (302, 540));
        // Its wave is of the recording, not of the copy.
        assert_eq!(film.file.as_ref(), Some(&capture.video_file));
        assert_eq!(jobs(&s).len(), 1);
    }

    #[test]
    fn a_cancelled_light_copy_waits_for_the_user() {
        let s = setup(13);
        let capture = recorded(&s, (1920, 1080));
        s.h.media.hold.store(true, Ordering::SeqCst);
        played(&s, &capture);
        let job = jobs(&s)[0].id();
        s.app.cancel_job(job).unwrap();
        wait_done(&s.app, job);
        assert_eq!(played(&s, &capture), StageVideo::Stopped);
        assert_eq!(jobs(&s).len(), 1);

        s.app.get_recording_ready(&capture).unwrap();
        s.app.get_recording_ready(&capture).unwrap();
        assert_eq!(jobs(&s).len(), 2);
        s.h.media.hold.store(false, Ordering::SeqCst);
        wait_done(&s.app, jobs(&s)[1].id());
        assert!(matches!(played(&s, &capture), StageVideo::Film(_)));
    }

    #[test]
    fn a_recording_no_copy_can_be_made_of_plays_itself() {
        let s = setup(13);
        let capture = recorded(&s, (1080, 1920));
        (s.h.media.failing.lock().unwrap()).push(capture.video_file.clone());
        played(&s, &capture);
        let job = wait_done(&s.app, jobs(&s)[0].id());
        assert_eq!(job.state(), JobState::Failed);
        let video = file_of(&played(&s, &capture));
        assert!(video.contains(&capture.video_file), "{video}");
        assert!(!video.contains("proxy"), "{video}");
        // Not tried again each time the stage is drawn.
        assert_eq!(jobs(&s).len(), 1);
    }

    #[test]
    fn a_recording_that_is_gone_is_said_and_its_takes_stay() {
        let s = setup(13);
        let capture = recorded(&s, (1080, 1920));
        s.h.files
            .remove(capture.project, &capture.video_file)
            .unwrap();
        assert_eq!(played(&s, &capture), StageVideo::RecordingGone);
        assert_eq!(s.app.recording_path(&capture), None);
        assert!(jobs(&s).is_empty());
        let view = s.app.narration(capture.project).unwrap();
        assert_eq!(view.capture.unwrap().takes, capture.takes);
    }

    #[test]
    fn a_removed_recording_leaves_nothing_behind() {
        let s = setup(13);
        let capture = recorded(&s, (1080, 1920));
        played(&s, &capture);
        wait_done(&s.app, jobs(&s)[0].id());
        assert!(left_of(&s, &capture).len() > 1);
        s.app.remove_capture(capture.project).unwrap();
        assert_eq!(left_of(&s, &capture), Vec::<String>::new());
    }

    #[test]
    fn a_recording_removed_while_its_copy_is_made_leaves_nothing_behind() {
        // Removed by itself, and with its narration, which leaves the job
        // to find out.
        for replaced in [false, true] {
            let s = setup(13);
            let capture = recorded(&s, (1080, 1920));
            s.h.media.hold.store(true, Ordering::SeqCst);
            played(&s, &capture);
            let job = jobs(&s)[0].id();
            if replaced {
                s.h.db.delete_capture(capture.project).unwrap();
            } else {
                s.app.remove_capture(capture.project).unwrap();
            }
            s.h.media.hold.store(false, Ordering::SeqCst);
            wait_done(&s.app, job);
            let left = left_of(&s, &capture);
            assert_eq!(left, Vec::<String>::new(), "{replaced}");
        }
    }

    #[test]
    fn another_narration_takes_the_light_copy_too() {
        let s = setup(13);
        let capture = recorded(&s, (1080, 1920));
        played(&s, &capture);
        wait_done(&s.app, jobs(&s)[0].id());
        let job = s
            .app
            .generate_narration(capture.project, PicturesConsent::Ask, BudgetConsent::Ask)
            .unwrap();
        wait_done(&s.app, job);
        assert_eq!(left_of(&s, &capture), Vec::<String>::new());
    }

    #[test]
    fn a_takes_picture_is_of_its_middle() {
        let s = setup(13);
        let capture = recorded(&s, (1080, 1920));
        let take = &capture.takes.as_slice()[0];
        let at = take_moment(take);
        assert!(take.start < at && at < take.end);
        assert_eq!(at - take.start, take.length() / 2);
    }
}
