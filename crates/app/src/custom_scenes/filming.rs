//! The job that films custom scenes (*Filming*): free, with no key, budget
//! or consent. It films every page of a video that has no clip for what
//! its scene wants now. Bardo starts it wherever a composed scene would be
//! composed again, and once the jobs that could have moved a scene end;
//! never while a job of the scenes runs.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::PoisonError;
use std::time::SystemTime;

use bardo_domain::{
    CodeFinding, FilmedClip, FrameShape, Job, JobFailure, JobFailureKind, JobId, JobKind, JobState,
    Narration, NotFilmed, NotFilmedWhy, PageVersion, RepositoryError, ScenePlanId, VideoProjectId,
};
use bardo_media::filmer::read::{self, Words};
use bardo_media::filmer::{FilmError, Scene};
use serde::{Deserialize, Serialize};

use super::maker::{Camera, failure_of, findings_of, numbers_found};
use super::{CustomStage, VideoFacts, Wanted, to_film, unexpected};
use crate::Bardo;
use crate::composed_scenes::{JobMonitor, said_words};
use crate::jobs::{JobContext, JobHandler};
use crate::scenes::to_json;
use crate::video_models::video_of_payload;

/// What a filming job works on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct FilmingPayload {
    project: String,
    plan: String,
    /// The scenes the user asked for (*Film now*), tried once more though
    /// they would not film before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    again: Vec<usize>,
}

/// Runs filming jobs.
pub(crate) struct FilmingHandler {
    pub(crate) stage: CustomStage,
}

/// How one scene's clip went.
enum Filmed {
    Made(FilmedClip, Vec<CodeFinding>),
    Not(NotFilmedWhy, JobFailure),
    Stopped,
}

impl JobHandler for FilmingHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let payload: FilmingPayload = serde_json::from_str(payload).map_err(unexpected)?;
        let project: VideoProjectId = crate::scenes::id(&payload.project)?;
        let plan_id: ScenePlanId = crate::scenes::id(&payload.plan)?;
        // Each scene once for what it wants: one that changed meanwhile is
        // tried again.
        let mut tried: Vec<(usize, String)> = Vec::new();
        let mut failed: Option<JobFailure> = None;
        loop {
            if cx.should_stop() {
                return Ok(());
            }
            let Some(plan) = self.stage.plan(project, plan_id).map_err(unexpected)? else {
                return Ok(());
            };
            let Some(facts) = self.stage.facts(project).map_err(unexpected)? else {
                return Ok(());
            };
            let narration = self
                .stage
                .narrations
                .narration(project)
                .map_err(unexpected)?;
            // Timed for a narration that is gone: filmed once it is fitted.
            if plan.is_stale(narration.as_ref()) {
                break;
            }
            let waiting: Vec<(usize, String, Wanted)> = plan
                .scenes()
                .iter()
                .enumerate()
                .filter_map(|(index, scene)| {
                    let wanted = Wanted::of(scene, narration.as_ref(), facts.colours);
                    let again = payload.again.contains(&index);
                    let fingerprint = to_film(scene, &wanted, again)?;
                    let tried = tried
                        .iter()
                        .any(|(scene, made)| (*scene, made) == (index, &fingerprint));
                    (!tried).then_some((index, fingerprint, wanted))
                })
                .collect();
            let Some((index, fingerprint, wanted)) = waiting.first().cloned() else {
                break;
            };
            let total = tried.len() + waiting.len();
            let done = tried.len();
            tried.push((index, fingerprint.clone()));
            let scene = plan.scene(index).map_err(unexpected)?;
            let used = scene
                .custom_scene()
                .and_then(|custom| custom.in_use())
                .expect("it has a page to film");
            let filmed = {
                let monitor = JobMonitor {
                    cx: Some(cx),
                    done,
                    total,
                };
                let camera = Camera {
                    room: &self.stage.room,
                    media: self.stage.media.as_ref(),
                    files: self.stage.files.as_ref(),
                    project,
                    monitor: &monitor,
                };
                let said = said_words(narration.as_ref(), scene).join(" ");
                self.film(&camera, used, &wanted, &fingerprint, &said, &facts)
            };
            let page = used.page.clone();
            match filmed {
                Filmed::Stopped => return Ok(()),
                Filmed::Made(clip, findings) => {
                    self.keep(project, plan_id, index, &page, clip, findings)?;
                }
                Filmed::Not(why, failure) => {
                    // With no browser nothing else films either.
                    let scenes: Vec<(usize, String)> = match why {
                        NotFilmedWhy::NoBrowser => waiting
                            .into_iter()
                            .map(|(index, fingerprint, _)| (index, fingerprint))
                            .collect(),
                        _ => vec![(index, fingerprint)],
                    };
                    self.not_filmed(project, plan_id, &scenes, why, &failure.detail)?;
                    if why == NotFilmedWhy::NoBrowser {
                        return Err(failure);
                    }
                    failed.get_or_insert(JobFailure::new(
                        failure.kind,
                        format!(
                            "scene {} could not be filmed: {}",
                            index + 1,
                            failure.detail
                        ),
                    ));
                }
            }
            cx.save_checkpoint(
                format!("{} of {total} clips", tried.len()),
                bardo_domain::Progress::of(tried.len() as u64, total as u64),
            )
            .map_err(unexpected)?;
        }
        failed.map_or(Ok(()), Err)
    }
}

impl FilmingHandler {
    /// Films `used` for what its scene wants. The page is read again
    /// first, whoever wrote it.
    fn film(
        &self,
        camera: &Camera<'_>,
        used: &PageVersion,
        wanted: &Wanted,
        fingerprint: &str,
        said: &str,
        facts: &VideoFacts,
    ) -> Filmed {
        let not_drawn = |detail: String| {
            Filmed::Not(
                NotFilmedWhy::Page,
                JobFailure::new(JobFailureKind::Media, detail),
            )
        };
        let page = match read::read(&used.page, Words::Slots(&used.slots.numbers())) {
            Ok(page) => page,
            Err(refused) => {
                let why: Vec<String> = refused.iter().map(ToString::to_string).collect();
                return not_drawn(why.join("; "));
            }
        };
        let times = used.slots.times(&wanted.words).unwrap_or_default();
        let filmed = camera.film(&Scene {
            page: &page,
            shape: FrameShape::from(used.aspect()),
            colours: &wanted.colours,
            words: &times,
            length: wanted.length,
        });
        let (file, filmed) = match filmed {
            Ok(filmed) => filmed,
            Err(FilmError::Cancelled) => return Filmed::Stopped,
            Err(error @ (FilmError::CannotBeDrawn(_) | FilmError::NoTime(_))) => {
                return not_drawn(error.to_string());
            }
            Err(error @ FilmError::CannotRun(_)) => {
                return Filmed::Not(NotFilmedWhy::NoBrowser, failure_of(&error));
            }
            Err(error @ FilmError::Media(_)) => {
                return Filmed::Not(NotFilmedWhy::Files, failure_of(&error));
            }
        };
        let mut findings = findings_of(&filmed.findings);
        findings.extend(numbers_found(
            &page,
            &used.numbers,
            used.language().unwrap_or(facts.language),
            said,
            facts.language,
            &self.entries(facts),
        ));
        let clip = FilmedClip {
            file,
            fingerprint: fingerprint.to_owned(),
            length_ms: u64::try_from(wanted.length.as_millis()).unwrap_or(u64::MAX),
            browser: filmed.browser,
        };
        Filmed::Made(clip, findings)
    }

    /// Every entry of the dossier: a number that names one is looked up in
    /// it, confirmed or not (the value check says which).
    fn entries(&self, facts: &VideoFacts) -> Vec<bardo_domain::DossierEntry> {
        if facts.video.is_ad() {
            return Vec::new();
        }
        match self.stage.dossiers.dossier(facts.video.id) {
            Ok(dossier) => dossier
                .map(|dossier| dossier.entries().to_vec())
                .unwrap_or_default(),
            Err(error) => {
                tracing::warn!("could not read the entries a page names: {error}");
                Vec::new()
            }
        }
    }

    /// Takes the clip in. The scene may show another page by now: the clip
    /// then goes.
    fn keep(
        &self,
        project: VideoProjectId,
        plan: ScenePlanId,
        index: usize,
        page: &str,
        clip: FilmedClip,
        findings: Vec<CodeFinding>,
    ) -> Result<(), JobFailure> {
        let file = clip.file.clone();
        let drop_clip = || self.stage.remove(project, [file.clone()]);
        let Some(mut plan) = self.stage.plan(project, plan).map_err(unexpected)? else {
            drop_clip();
            return Ok(());
        };
        let gone = match plan
            .scene_mut(index, SystemTime::now())
            .map_err(unexpected)?
            .custom_scene_mut()
        {
            Some(custom) => custom.add_clip(page, clip, findings),
            None => Some(file.clone()),
        };
        if let Err(error) = self.stage.plans.save_custom_scene(&plan, index) {
            drop_clip();
            return Err(unexpected(error));
        }
        self.stage.remove(project, gone);
        Ok(())
    }

    /// Says on each scene why it was not filmed, so that it is not tried
    /// over and over for the same thing.
    fn not_filmed(
        &self,
        project: VideoProjectId,
        plan: ScenePlanId,
        scenes: &[(usize, String)],
        why: NotFilmedWhy,
        detail: &str,
    ) -> Result<(), JobFailure> {
        let Some(mut plan) = self.stage.plan(project, plan).map_err(unexpected)? else {
            return Ok(());
        };
        for (index, fingerprint) in scenes {
            let used = plan
                .scene_mut(*index, SystemTime::now())
                .map_err(unexpected)?
                .custom_scene_mut()
                .and_then(|custom| custom.in_use_mut());
            if let Some(used) = used {
                used.not_filmed = Some(NotFilmed {
                    fingerprint: fingerprint.clone(),
                    why,
                    detail: detail.to_owned(),
                });
                self.stage
                    .plans
                    .save_custom_scene(&plan, *index)
                    .map_err(unexpected)?;
            }
        }
        Ok(())
    }
}

/// The jobs that ended and were looked at for what they left to film.
#[derive(Default)]
pub(crate) struct FilmingWatch(Mutex<HashSet<JobId>>);

impl FilmingWatch {
    /// Takes the jobs there are as Bardo opens for seen: nothing is filmed
    /// by only opening it.
    pub(crate) fn opened_on(jobs: &[Job]) -> Self {
        Self(Mutex::new(
            jobs.iter()
                .filter(|job| !job.state().is_active())
                .map(Job::id)
                .collect(),
        ))
    }

    /// The videos of jobs that may have moved a scene and ended since it
    /// was last asked.
    fn moved(&self, jobs: &[Job], at_work: impl Fn(&Job) -> bool) -> HashSet<VideoProjectId> {
        let mut seen = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        jobs.iter()
            .filter(|job| {
                matches!(
                    job.kind(),
                    JobKind::ScenePlan
                        | JobKind::SceneImages
                        | JobKind::SceneClips
                        | JobKind::SceneWriting
                        | JobKind::Filming
                        | JobKind::ThreeDWriting
                        | JobKind::ThreeDDrawing
                        | JobKind::Narration
                        | JobKind::NarrationImport
                        | JobKind::Capture
                )
            })
            // One the user stopped, or that failed for no reason a scene
            // keeps, waits for *Film now*: it would only end the same.
            .filter(|job| {
                job.kind() != JobKind::Filming
                    || job.state() != JobState::Cancelled
                        && job
                            .failure()
                            .is_none_or(|failure| failure.kind != JobFailureKind::Unexpected)
            })
            .filter(|job| match at_work(job) {
                // One run again is looked at again as it ends.
                true => {
                    seen.remove(&job.id());
                    false
                }
                false => seen.insert(job.id()),
            })
            .filter_map(|job| video_of_payload(job.payload()))
            .collect()
    }
}

impl Bardo {
    /// Films what the jobs that ended since the last call left waiting, and
    /// writes the names of 3D scenes: free, in the background. Call it whenever a job ends.
    pub fn film_after_jobs(&self) {
        for video in self
            .filming_watch
            .moved(&self.jobs(), |job| self.at_work(job))
        {
            self.film_waiting_quietly(video);
            self.name_waiting_quietly(video);
        }
    }

    /// Starts filming what `project`'s scenes wait for, if anything does
    /// and no job of its scenes runs: that one's end starts it. What
    /// called stands either way.
    pub(crate) fn film_waiting_quietly(&self, project: VideoProjectId) {
        if let Err(error) = self.film_waiting(project, &[]) {
            tracing::warn!("could not film a video's scenes: {error}");
        }
    }

    /// Queues a filming job when a scene of `project` waits for one, those
    /// of `again` though they would not film before.
    pub(crate) fn film_waiting(
        &self,
        project: VideoProjectId,
        again: &[usize],
    ) -> Result<Option<JobId>, RepositoryError> {
        // Its own end looks again.
        if self.scenes_busy(project) || self.clips_running(project) || self.narration_busy(project)
        {
            return Ok(None);
        }
        let Some(plan) = self.scene_plans.scene_plan(project)? else {
            return Ok(None);
        };
        if !plan.scenes().iter().any(|scene| scene.is_custom_scene()) {
            return Ok(None);
        }
        let narration = self.narrations.narration(project)?;
        if plan.is_stale(narration.as_ref()) {
            return Ok(None);
        }
        if self
            .scenes_to_film(&plan, narration.as_ref(), again)?
            .is_empty()
        {
            return Ok(None);
        }
        let payload = FilmingPayload {
            project: project.to_string(),
            plan: plan.id.to_string(),
            again: again.to_vec(),
        };
        self.jobs
            .enqueue(Job::new(
                self.profile.id,
                JobKind::Filming,
                to_json(&payload),
            ))
            .map(Some)
    }

    /// The scenes of `plan` that a filming job started now would film.
    pub(crate) fn scenes_to_film(
        &self,
        plan: &bardo_domain::ScenePlan,
        narration: Option<&Narration>,
        again: &[usize],
    ) -> Result<Vec<usize>, RepositoryError> {
        let Some(facts) = self.custom.facts(plan.project)? else {
            return Ok(Vec::new());
        };
        Ok(plan
            .scenes()
            .iter()
            .enumerate()
            .filter(|(index, scene)| {
                scene.is_custom_scene() && {
                    let wanted = Wanted::of(scene, narration, facts.colours);
                    to_film(scene, &wanted, again.contains(index)).is_some()
                }
            })
            .map(|(index, _)| index)
            .collect())
    }
}
