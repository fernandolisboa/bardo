//! What the stages of a video play (#905): the cut as it is now, in the
//! shape a network's file takes and with what that file holds, from the
//! editor's proxies; or the rendered file itself. Nothing is rendered or
//! paid for to show either.

use std::collections::HashSet;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use bardo_domain::{AspectRatio, Job, JobKind, Render, Timeline, VideoProjectId};
use bardo_media::ffmpeg::{FrameSize, RenderPlan};

use crate::attribution::{CardOrder, plan_files};
use crate::control_videos::{ControlPlayer, file_plan};
use crate::editor::{ClipMedia, EditorView, PlanMedia, preview_size, timeline_plan};
use crate::proxies::{ProxyKind, proxy_name};
use crate::render::render_job_writes;
use crate::waves::WaveMaker;
use crate::{Bardo, RenderError, RenderReview, RenderTarget};

/// Which of the two is played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilmOf {
    /// The cut as it is now.
    Cut,
    /// A rendered file.
    File,
    /// The recording a capture's takes are cut from (#972).
    Recording,
}

/// What stands in a stage's player.
#[derive(Debug, Clone, PartialEq)]
pub enum StageVideo {
    Film(Arc<Film>),
    /// The editor's proxies of the cut are being made.
    Preparing {
        ready: usize,
        total: usize,
    },
    /// They wait: a render has the computer.
    AfterRender,
    /// Making them was cancelled: they are made when the user says so.
    Stopped,
    /// The rendered file is being written again.
    Rendering,
    /// The rendered file is not where it was.
    FileGone,
    /// Nor is the recording.
    RecordingGone,
}

/// Something to watch, at rest.
#[derive(Debug, Clone, PartialEq)]
pub struct Film {
    pub of: FilmOf,
    pub aspect: AspectRatio,
    pub duration: Duration,
    /// Where the cut has a file it cannot show, in order.
    pub offline: Vec<Range<Duration>>,
    pub(crate) project: VideoProjectId,
    pub(crate) plan: RenderPlan,
    pub(crate) size: FrameSize,
    /// The file it is, for its wave.
    pub(crate) file: Option<String>,
}

impl Film {
    /// Whether what shows at `at` is a file that cannot be shown.
    pub fn is_offline_at(&self, at: Duration) -> bool {
        self.offline.iter().any(|gone| gone.contains(&at))
    }
}

/// Where in `view`'s cut the preview has no file to show.
fn offline(view: &EditorView) -> Vec<Range<Duration>> {
    view.clips
        .iter()
        .filter(|clip| matches!(clip.media, ClipMedia::Missing | ClipMedia::ProxyFailed(_)))
        .map(|clip| clip.at..clip.at + clip.duration)
        .collect()
}

impl Bardo {
    pub(crate) fn is_rendering(&self) -> bool {
        self.jobs()
            .iter()
            .any(|job| job.kind() == JobKind::Render && job.state().is_active())
    }

    /// The cut of `project` as a file of `aspect` would hold it, or in its
    /// own shape. It is played from the editor's proxies, and queues those
    /// that are missing unless a render is at work.
    fn cut_film(
        &self,
        project: VideoProjectId,
        file: Option<(AspectRatio, bool, Option<&CardOrder>)>,
    ) -> Result<StageVideo, RenderError> {
        let mut view = self.editor_view(project)?;
        let rendering = self.is_rendering();
        if !rendering {
            view = self.queue_missing(view)?;
        }
        if view.waits_for_proxies() {
            let at_work = view.job.as_ref().is_some_and(|job| job.state().is_active());
            return Ok(if rendering && !at_work {
                StageVideo::AfterRender
            } else {
                StageVideo::Preparing {
                    ready: view.proxies_ready,
                    total: view.proxies_total,
                }
            });
        }
        if (view.clips.iter()).any(|clip| clip.media == ClipMedia::ProxyCancelled) {
            return Ok(StageVideo::Stopped);
        }
        let own = view.timeline.as_ref().map(Timeline::aspect);
        let (aspect, bare, card) = match (file, own) {
            (Some(file), _) => file,
            (None, Some(own)) => (own, false, None),
            (None, None) => return Err(RenderError::NoCut),
        };
        if bare {
            view.timeline = view.timeline.as_ref().map(Timeline::without_channel);
        }
        let framed =
            |media| timeline_plan(&view, &*self.files, aspect, media).ok_or(RenderError::NoCut);
        let mut plan = framed(PlanMedia::Proxies)?;
        // Credits go by the names of the files themselves.
        let source = self.attribution_source(&view.project)?;
        let originals = framed(PlanMedia::Originals)?;
        // In its own shape it is no network's: it ends on the card every
        // network's file ends on, the one the user asked for.
        let asked = file.is_none().then(|| {
            let credited = source.credited(&plan_files(&originals));
            let credits = source.credits(&credited);
            (credits.card_asked && !credits.card.is_empty()).then(|| source.card(&credited, aspect))
        });
        plan.credits = source.with_on_screen(originals).credits;
        let plan = match card.or(asked.flatten().as_ref()) {
            Some(card) => card.appended_to(plan),
            None => plan,
        };
        Ok(StageVideo::Film(Arc::new(Film {
            of: FilmOf::Cut,
            aspect,
            duration: plan.duration(),
            offline: offline(&view),
            project,
            plan,
            size: preview_size(aspect),
            file: None,
        })))
    }

    /// What Render plays for `target`: its file while it is the cut as it
    /// is now, else the cut as that file would hold it.
    pub fn target_video(
        &self,
        review: &RenderReview,
        target: &RenderTarget,
    ) -> Result<StageVideo, RenderError> {
        if let Some(last) = target.last.as_ref().filter(|_| target.last_current)
            && let file @ StageVideo::Film(_) = self.file_video(last)
        {
            return Ok(file);
        }
        self.cut_film(
            review.project,
            Some((
                target.preset.aspect,
                target.bare,
                review.card_of(target.account),
            )),
        )
    }

    /// The cut of `project` in its own shape: what a highlight's stage
    /// plays.
    pub fn cut_video(&self, project: VideoProjectId) -> Result<StageVideo, RenderError> {
        self.cut_film(project, None)
    }

    /// Makes the proxies of `project`'s cut that were cancelled.
    pub fn get_cut_ready(&self, project: VideoProjectId) -> Result<(), RenderError> {
        let view = self.editor_view(project)?;
        self.queue_missing_proxies(view, true)?;
        Ok(())
    }

    /// Whether the file `render` made is gone, `job` being the project's
    /// latest render: one it is writing again is not (#962).
    pub(crate) fn render_file_gone(&self, render: &Render, job: Option<&Job>) -> bool {
        !self.files.exists(render.project, &render.file)
            && !job.is_some_and(|job| render_job_writes(job, render.account))
    }

    /// The file `render` made.
    pub fn file_video(&self, render: &Render) -> StageVideo {
        // It is replaced once it is written: nothing may hold it open then.
        if self
            .latest_render_job(render.project)
            .is_some_and(|job| render_job_writes(&job, render.account))
        {
            return StageVideo::Rendering;
        }
        if !self.files.exists(render.project, &render.file) {
            return StageVideo::FileGone;
        }
        let path = self.render_path(render);
        let duration = render.duration;
        StageVideo::Film(Arc::new(Film {
            of: FilmOf::File,
            aspect: render.preset.aspect,
            duration,
            offline: Vec::new(),
            project: render.project,
            plan: file_plan(&path, duration, path.clone(), duration),
            size: preview_size(render.preset.aspect),
            file: Some(render.file.clone()),
        }))
    }

    /// Plays `film` once told to.
    pub fn film_player(&self, film: &Film) -> ControlPlayer {
        ControlPlayer::of_plan(
            Arc::clone(&self.media),
            Arc::clone(&self.audio),
            film.plan.clone(),
            film.duration,
            film.size,
        )
    }

    /// What gets the wave of `film`, and how many of its sounds it would
    /// be read from: with more of them there, it is another wave. `None`
    /// while there is none. A file's is made by its render; for one
    /// rendered before that, it is made here when `make` says so.
    pub fn film_wave(&self, film: &Film, make: bool) -> Option<(WaveMaker, usize)> {
        let has = |file: &str| {
            self.files
                .exists(film.project, &proxy_name(file, ProxyKind::Audio))
        };
        let there = match &film.file {
            Some(file) => usize::from(make || has(file)),
            None => (film.plan.audio.iter().flat_map(|track| &track.clips))
                .filter_map(|clip| Path::new(&clip.source).file_name()?.to_str())
                .collect::<HashSet<_>>()
                .into_iter()
                .filter(|file| has(file))
                .count(),
        };
        (there > 0).then(|| {
            let maker = WaveMaker::new(
                Arc::clone(&self.files),
                Arc::clone(&self.media),
                film.project,
                match &film.file {
                    Some(file) => crate::waves::WaveOf::File(file.clone()),
                    None => crate::waves::WaveOf::Mix(film.plan.audio.clone(), film.duration),
                },
            );
            (maker, there)
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::atomic::Ordering;

    use bardo_domain::{CaptionStyle, Network, NetworkAccountId, ProjectFiles as _};
    use bardo_media::ffmpeg::ClipSource;

    use super::*;
    use crate::EditAction;
    use crate::render::tests::{checked, rendered_project, target};
    use crate::scenes::tests::{Harness, done, wait_done};

    fn film(video: StageVideo) -> Arc<Film> {
        match video {
            StageVideo::Film(film) => film,
            other => panic!("nothing to play: {other:?}"),
        }
    }

    /// Waits for the proxies and the depths: with one more depth read, a
    /// cut is another to play.
    fn proxies_done(app: &Bardo, project: VideoProjectId) {
        let view = app.editor_view(project).unwrap();
        for job in [view.job, view.depth_job].into_iter().flatten() {
            wait_done(app, job.id());
        }
        assert!(!app.editor_view(project).unwrap().waits_for_proxies());
    }

    fn on_render(app: &Bardo, project: VideoProjectId, account: NetworkAccountId) -> StageVideo {
        let review = app.render_review(project).unwrap();
        app.target_video(&review, target(&review, account)).unwrap()
    }

    fn sources(plan: &RenderPlan) -> Vec<String> {
        let name = |path: &Path| path.file_name().unwrap().to_string_lossy().into_owned();
        (plan.video.iter())
            .filter_map(|clip| match &clip.source {
                ClipSource::Video(path) | ClipSource::Still(path) => Some(name(path)),
                _ => None,
            })
            .collect()
    }

    /// Checks that `played` holds what `rendered` does: only the pictures
    /// come from other files.
    fn plays_as(played: &RenderPlan, rendered: &RenderPlan) {
        assert_eq!(played.duration(), rendered.duration());
        assert_eq!(played.captions, rendered.captions);
        assert_eq!(played.credits, rendered.credits);
        assert_eq!(played.extras, rendered.extras);
        assert_eq!(played.audio, rendered.audio);
        assert_eq!(played.video.len(), rendered.video.len());
        for (played, rendered) in played.video.iter().zip(&rendered.video) {
            assert_eq!(played.duration, rendered.duration);
            assert_eq!(played.framing, rendered.framing);
        }
    }

    /// Checks the cut played for every network of `project` against
    /// `rendered`, what its file was last made of.
    pub(crate) fn plays_what_was_rendered(
        app: &Bardo,
        project: VideoProjectId,
        rendered: impl Fn(Network) -> RenderPlan,
    ) {
        app.cut_video(project).unwrap();
        proxies_done(app, project);
        let review = app.render_review(project).unwrap();
        for target in review.targets.iter().filter(|target| target.last.is_some()) {
            let file = (
                target.preset.aspect,
                target.bare,
                review.card_of(target.account),
            );
            let cut = film(app.cut_film(project, Some(file)).unwrap());
            plays_as(&cut.plan, &rendered(target.network));
        }
    }

    /// What `project`'s own cut plays as.
    pub(crate) fn own_plan(app: &Bardo, project: VideoProjectId) -> RenderPlan {
        film(app.cut_video(project).unwrap()).plan.clone()
    }

    #[test]
    fn a_network_plays_the_cut_as_its_file_would_hold_it() {
        let h = Harness::new();
        let app = h.start();
        let (project, youtube, kick) = rendered_project(&h, &app);
        proxies_done(&app, project.id);

        let upright = film(on_render(&app, project.id, youtube.id));
        let wide = film(on_render(&app, project.id, kick.id));
        assert_eq!((upright.of, wide.of), (FilmOf::Cut, FilmOf::Cut));
        assert_eq!(upright.aspect, AspectRatio::Vertical);
        assert_eq!(wide.aspect, AspectRatio::Landscape);
        assert!(upright.size.height > upright.size.width);
        assert_ne!(upright, wide);
        assert_eq!(
            wide,
            film(app.cut_video(project.id).unwrap()),
            "its own shape"
        );

        // The render gets the same, from the files and not their proxies.
        let review = checked(&app, project.id);
        done(&app, app.start_render(&review, &[youtube.id]).unwrap());
        let rendered = &h.media.renders()[0].plan;
        let played = &upright.plan;
        plays_as(played, rendered);
        assert_ne!(sources(played), sources(rendered));
        assert!(sources(played).iter().all(|name| name.contains("proxy")));
    }

    #[test]
    fn a_file_plays_while_it_is_the_cut_as_it_is() {
        let h = Harness::new();
        let app = h.start();
        let (project, youtube, kick) = rendered_project(&h, &app);
        proxies_done(&app, project.id);
        let review = checked(&app, project.id);
        done(&app, app.start_render(&review, &[youtube.id]).unwrap());

        let last = target(&app.render_review(project.id).unwrap(), youtube.id)
            .last
            .clone()
            .unwrap();
        let file = film(on_render(&app, project.id, youtube.id));
        assert_eq!(file.of, FilmOf::File);
        assert_eq!(file.duration, last.duration);
        assert_eq!(StageVideo::Film(file.clone()), app.file_video(&last));
        assert_eq!(film(on_render(&app, project.id, kick.id)).of, FilmOf::Cut);
        // Its wave was made with it.
        assert!(app.film_wave(&file, false).is_some());

        // The cut moves on: Render shows it, Publish keeps to the file.
        let mut editor = app.open_editor(project.id).unwrap();
        app.edit(
            &mut editor,
            EditAction::SetCaptionStyle(CaptionStyle::Punch),
        )
        .unwrap();
        assert_eq!(
            film(on_render(&app, project.id, youtube.id)).of,
            FilmOf::Cut
        );
        assert_eq!(film(app.file_video(&last)), file);

        h.files.remove(project.id, &last.file).unwrap();
        assert_eq!(app.file_video(&last), StageVideo::FileGone);
    }

    #[test]
    fn render_plays_the_cut_where_its_file_is_gone() {
        let h = Harness::new();
        let app = h.start();
        let (project, youtube, _) = rendered_project(&h, &app);
        proxies_done(&app, project.id);
        let review = checked(&app, project.id);
        done(&app, app.start_render(&review, &[youtube.id]).unwrap());
        assert_eq!(
            film(on_render(&app, project.id, youtube.id)).of,
            FilmOf::File
        );
        let file = app.renders(project.id).unwrap()[0].file.clone();
        h.files.remove(project.id, &file).unwrap();
        assert_eq!(
            film(on_render(&app, project.id, youtube.id)).of,
            FilmOf::Cut
        );
    }

    #[test]
    fn a_file_being_written_again_is_not_held_open() {
        let h = Harness::new();
        let app = h.start();
        let (project, youtube, kick) = rendered_project(&h, &app);
        proxies_done(&app, project.id);
        let review = checked(&app, project.id);
        done(
            &app,
            app.start_render(&review, &[youtube.id, kick.id]).unwrap(),
        );
        let review = checked(&app, project.id);
        let [mine, other] =
            [youtube.id, kick.id].map(|account| target(&review, account).last.clone().unwrap());

        h.media.render_hold.store(true, Ordering::SeqCst);
        let job = app.start_render(&review, &[youtube.id]).unwrap();
        assert_eq!(app.file_video(&mine), StageVideo::Rendering);
        assert_eq!(film(app.file_video(&other)).of, FilmOf::File);
        // Render plays the cut meanwhile.
        assert_eq!(
            film(on_render(&app, project.id, youtube.id)).of,
            FilmOf::Cut
        );
        h.media.render_hold.store(false, Ordering::SeqCst);
        done(&app, job);
        let again = target(&app.render_review(project.id).unwrap(), youtube.id)
            .last
            .clone()
            .unwrap();
        assert_eq!(film(app.file_video(&again)).of, FilmOf::File);
    }

    #[test]
    fn missing_proxies_are_made_but_not_beside_a_render() {
        let h = Harness::new();
        let app = h.start();
        let (project, youtube, _) = rendered_project(&h, &app);
        proxies_done(&app, project.id);
        let review = checked(&app, project.id);
        h.media.render_hold.store(true, Ordering::SeqCst);
        let render = app.start_render(&review, &[youtube.id]).unwrap();

        for name in h.files.names(project.id) {
            if name.contains("proxy") {
                h.files.remove(project.id, &name).unwrap();
            }
        }
        let jobs = app.jobs().len();
        assert_eq!(app.cut_video(project.id).unwrap(), StageVideo::AfterRender);
        assert_eq!(app.jobs().len(), jobs, "nothing beside the render");

        h.media.render_hold.store(false, Ordering::SeqCst);
        wait_done(&app, render);
        h.media.hold.store(true, Ordering::SeqCst);
        let preparing = app.cut_video(project.id).unwrap();
        assert!(
            matches!(preparing, StageVideo::Preparing { ready, total } if ready < total),
            "{preparing:?}"
        );
        assert_eq!(app.jobs().len(), jobs + 1);
        h.media.hold.store(false, Ordering::SeqCst);
        proxies_done(&app, project.id);
        film(app.cut_video(project.id).unwrap());
    }

    #[test]
    fn cancelled_proxies_wait_for_the_user() {
        let h = Harness::new();
        let app = h.start();
        let (project, ..) = rendered_project(&h, &app);
        proxies_done(&app, project.id);
        for name in h.files.names(project.id) {
            if name.contains("proxy") {
                h.files.remove(project.id, &name).unwrap();
            }
        }
        h.media.hold.store(true, Ordering::SeqCst);
        app.cut_video(project.id).unwrap();
        let job = app.editor_view(project.id).unwrap().job.unwrap().id();
        app.cancel_job(job).unwrap();
        h.media.hold.store(false, Ordering::SeqCst);
        wait_done(&app, job);
        let jobs = app.jobs().len();
        assert_eq!(app.cut_video(project.id).unwrap(), StageVideo::Stopped);
        assert_eq!(app.jobs().len(), jobs, "nothing starts by itself");

        app.get_cut_ready(project.id).unwrap();
        proxies_done(&app, project.id);
        film(app.cut_video(project.id).unwrap());
    }

    #[test]
    fn a_folder_that_moved_is_another_film() {
        let h = Harness::new();
        let app = h.start();
        let (project, ..) = rendered_project(&h, &app);
        proxies_done(&app, project.id);
        let here = film(app.cut_video(project.id).unwrap());
        assert_eq!(film(app.cut_video(project.id).unwrap()), here);
        let mut moved = (*here).clone();
        for clip in &mut moved.plan.video {
            if let ClipSource::Video(path) | ClipSource::Still(path) = &mut clip.source {
                *path = Path::new("/elsewhere").join(path.file_name().unwrap());
            }
        }
        assert_ne!(moved, *here, "the player is made anew");
    }

    #[test]
    fn a_player_shows_where_it_is_and_decodes_nothing_more() {
        let h = Harness::new();
        let app = h.start();
        let (project, _, kick) = rendered_project(&h, &app);
        proxies_done(&app, project.id);
        let film = film(on_render(&app, project.id, kick.id));
        let before = h.media.previews().len();
        let mut player = app.film_player(&film);
        assert_eq!(h.media.previews().len(), before);

        player.go(Duration::from_millis(500));
        assert!(!player.is_playing() && player.needs_ticks());
        while player.needs_ticks() {
            player.tick(std::time::Instant::now());
        }
        assert_eq!(player.position(), Duration::from_millis(500));
        let asked = &h.media.previews()[before..];
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].from, Duration::from_millis(500));
        assert_eq!(asked[0].plan, film.plan);

        // It plays on from there, and a jump keeps it playing.
        player.resume();
        assert!(player.is_playing());
        player.go(Duration::ZERO);
        assert!(player.is_playing());
        assert_eq!(player.position(), Duration::ZERO);
        // The end is shown by its last picture.
        player.stop();
        player.go(film.duration * 2);
        assert_eq!(player.position(), film.duration);
        assert!(h.media.previews().last().unwrap().from < film.duration);
    }
}
