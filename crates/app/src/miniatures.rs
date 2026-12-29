//! Miniatures (#400, docs/spec/interface-styles.md *Miniatures*): the
//! picture that stands for a video wherever it is listed, and the small
//! copies a list shows of it.
//!
//! A view carries the picture's path and nothing of the file itself; a
//! screen hands the paths to a [`MiniatureWorker`] on a background thread
//! and keeps what came back in a [`MiniatureBook`]. Until a miniature is
//! there the list shows the placeholder, so no list waits for the disk.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bardo_domain::{MiniatureShelf, Miniatures, VideoProjectId};

use crate::Bardo;

/// The most bytes a video's frame takes on its way to its miniature.
const FRAME_BYTES: u64 = 4 * 1024 * 1024;

/// Makes and finds miniatures off the interface thread: a handle a
/// background task owns.
#[derive(Clone)]
pub struct MiniatureWorker {
    cache: Arc<dyn Miniatures>,
    shelf: MiniatureShelf,
    media: Arc<dyn bardo_media::MediaEngine>,
}

impl MiniatureWorker {
    /// Where the miniature of `picture` is, made now when the cache has
    /// none for the file as it is; `None` when the picture is gone or
    /// cannot be read. Reads the disk: for a background thread.
    pub fn miniature(&self, picture: &Path) -> Option<PathBuf> {
        self.cache.miniature(
            self.shelf,
            picture,
            &|picture| match bardo_media::miniature(picture) {
                Ok(bytes) => Some(bytes),
                Err(error) => {
                    tracing::debug!("no miniature of {}: {error}", picture.display());
                    None
                }
            },
        )
    }

    /// The miniature of the video file at `video` (#705): its frame at
    /// `at`. As [`Self::miniature`], once for that moment of the file as it is.
    pub fn video_miniature(&self, video: &Path, at: Duration) -> Option<PathBuf> {
        self.cache.frame(self.shelf, video, Some(at), &|video| {
            // The media tools write a file: one of our own, gone after.
            let frame = std::env::temp_dir().join(format!("bardo-{}.jpg", uuid::Uuid::new_v4()));
            let taken = self
                .media
                .board_still(video, at, bardo_media::MINIATURE_BOX.1, &frame, FRAME_BYTES)
                .map_err(|error| error.to_string())
                .and_then(|()| bardo_media::miniature(&frame).map_err(|error| error.to_string()));
            let _ = std::fs::remove_file(&frame);
            match taken {
                Ok(bytes) => Some(bytes),
                Err(error) => {
                    tracing::debug!("no miniature of {}: {error}", video.display());
                    None
                }
            }
        })
    }

    /// Removes the miniatures nothing asked for in a month. For a
    /// background thread, once per run.
    pub fn sweep(&self) {
        self.cache.sweep();
    }
}

/// What a list shows in a picture's slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MiniatureSlot<'a> {
    /// The miniature, at this path.
    Ready(&'a Path),
    /// The placeholder: no picture yet, one still being made, or one
    /// that cannot be read.
    Placeholder,
}

/// A picture a screen lists: an image file, or a moment of a video.
pub type Pictured = (PathBuf, Option<Duration>);

/// The miniatures a screen has asked for, by their picture: which are
/// there, and which are being made. Pure: it never touches the disk.
#[derive(Debug, Default)]
pub struct MiniatureBook {
    ready: HashMap<Pictured, PathBuf>,
    asked: HashSet<Pictured>,
}

impl MiniatureBook {
    /// Notes that the screen lists `pictures` now, and gives the ones to
    /// hand to the worker, in order: every picture not already on its
    /// way. One already there is asked for again (the file may have
    /// changed under its name) and keeps showing meanwhile.
    pub fn want(&mut self, pictures: impl IntoIterator<Item = Pictured>) -> Vec<Pictured> {
        let mut wanted = Vec::new();
        for picture in pictures {
            if self.asked.insert(picture.clone()) {
                wanted.push(picture);
            }
        }
        wanted
    }

    /// The worker's answer for `picture`.
    pub fn made(&mut self, picture: &Pictured, miniature: Option<PathBuf>) {
        self.asked.remove(picture);
        match miniature {
            Some(miniature) => {
                self.ready.insert(picture.clone(), miniature);
            }
            None => {
                self.ready.remove(picture);
            }
        }
    }

    /// What the slot of `picture` shows now.
    pub fn slot(&self, picture: Option<&Pictured>) -> MiniatureSlot<'_> {
        match picture.and_then(|picture| self.ready.get(picture)) {
            Some(miniature) => MiniatureSlot::Ready(miniature),
            None => MiniatureSlot::Placeholder,
        }
    }

    /// Whether any miniature is still on its way.
    pub fn waiting(&self) -> bool {
        !self.asked.is_empty()
    }
}

impl Bardo {
    /// The picture that stands for `video` (`ScenePlan::miniature`), as a
    /// path in its folder, with the moment of it for a scene that is only a
    /// clip; `None` before its plan has a picture. A highlight's is the
    /// moment its piece starts on (#709). Reads the plan or the piece's
    /// record, never the file.
    pub fn video_picture(&self, video: VideoProjectId) -> Option<Pictured> {
        let plan = match self.scene_plans.scene_plan(video) {
            Ok(Some(plan)) => plan,
            Ok(None) => return self.highlight_picture(video),
            Err(error) => {
                tracing::warn!("could not read a video's plan for its miniature: {error}");
                return None;
            }
        };
        let (file, at) = plan.miniature()?;
        Some((self.files.path(video, file), at))
    }

    fn highlight_picture(&self, video: VideoProjectId) -> Option<Pictured> {
        match self.highlight_pieces.highlight_piece(video) {
            Ok(piece) => {
                let piece = piece?;
                Some((
                    self.files.path(video, &piece.picture),
                    Some(piece.stretch.start),
                ))
            }
            Err(error) => {
                tracing::warn!("could not read a highlight for its miniature: {error}");
                None
            }
        }
    }

    /// The shelf of the cache the open project's miniatures go on: its
    /// own, or the loose videos' with no project open.
    pub fn miniature_shelf(&self) -> MiniatureShelf {
        match self.open_project_id() {
            Ok(Some(project)) if !self.loose_open() => MiniatureShelf::Project(project),
            _ => MiniatureShelf::Loose,
        }
    }

    /// A handle that makes the open project's miniatures on a background
    /// thread.
    pub fn miniature_worker(&self) -> MiniatureWorker {
        MiniatureWorker {
            cache: Arc::clone(&self.miniatures),
            shelf: self.miniature_shelf(),
            media: Arc::clone(&self.media),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use bardo_domain::{Generation, GenerationId, Provider, SceneImage};

    use super::*;
    use crate::scenes::tests::Harness;

    fn image(plan: &bardo_domain::ScenePlan, file: &str) -> SceneImage {
        SceneImage {
            file: file.into(),
            generation: Generation {
                id: GenerationId::new(),
                provider: Provider::Gemini,
                prompt: "Draw.".into(),
                output: file.into(),
                ..plan.generation.clone()
            },
        }
    }

    #[test]
    fn a_video_with_no_plan_or_no_picture_has_none() {
        let h = Harness::new();
        let app = h.start();
        let narrated = h.narrated_project(&app);
        assert_eq!(app.video_picture(narrated.id), None);
        assert_eq!(app.video_picture(VideoProjectId::new()), None);
    }

    #[test]
    fn the_first_scene_with_a_picture_gives_the_videos_path() {
        let h = Harness::new();
        let app = h.start();
        let (project, mut plan) = h.planned_project(&app);
        assert_eq!(app.video_picture(project.id), None, "nothing drawn yet");

        // The first scene has no picture: the second's stands for it.
        let now = SystemTime::now();
        let second = image(&plan, "scene-2.png");
        plan.scene_mut(1, now).unwrap().add_image(second);
        app.scene_plans.save_scene(&plan, 1).unwrap();
        assert_eq!(
            app.video_picture(project.id),
            Some((app.files.path(project.id, "scene-2.png"), None))
        );
    }

    #[test]
    fn a_picture_waiting_for_review_does_not_change_the_videos() {
        let h = Harness::new();
        let app = h.start();
        let (project, mut plan) = h.planned_project(&app);
        let now = SystemTime::now();
        let kept = image(&plan, "kept.png");
        let new = image(&plan, "new.png");
        let scene = plan.scene_mut(0, now).unwrap();
        scene.add_image(kept);
        scene.add_image(new);
        app.scene_plans.save_scene(&plan, 0).unwrap();
        assert_eq!(
            app.video_picture(project.id),
            Some((app.files.path(project.id, "kept.png"), None))
        );

        plan.scene_mut(0, now).unwrap().accept_image().unwrap();
        app.scene_plans.save_scene(&plan, 0).unwrap();
        assert_eq!(
            app.video_picture(project.id),
            Some((app.files.path(project.id, "new.png"), None))
        );
    }

    #[test]
    fn the_book_asks_for_each_picture_once_while_it_is_on_its_way() {
        let mut book = MiniatureBook::default();
        let (a, b) = (
            (PathBuf::from("a.png"), None),
            (PathBuf::from("b.mp4"), Some(Duration::from_secs(9))),
        );
        // Another moment of the same video is another picture.
        assert_eq!(
            book.slot(Some(&(b.0.clone(), None))),
            MiniatureSlot::Placeholder
        );
        assert_eq!(book.want([a.clone(), b.clone()]), [a.clone(), b.clone()]);
        // Listed again before the worker answered: nothing new to make.
        assert!(book.want([a.clone(), b.clone(), a.clone()]).is_empty());
        assert!(book.waiting());
        assert_eq!(book.slot(Some(&a)), MiniatureSlot::Placeholder);

        book.made(&a, Some(PathBuf::from("cache/a.jpg")));
        assert_eq!(
            book.slot(Some(&a)),
            MiniatureSlot::Ready(Path::new("cache/a.jpg"))
        );
        assert_eq!(book.slot(Some(&b)), MiniatureSlot::Placeholder);
        book.made(&b, None);
        assert_eq!(book.slot(Some(&b)), MiniatureSlot::Placeholder);
        assert!(!book.waiting());
        assert_eq!(book.slot(None), MiniatureSlot::Placeholder);
    }

    #[test]
    fn a_picture_listed_again_is_checked_again_and_keeps_showing_meanwhile() {
        let mut book = MiniatureBook::default();
        let a = (PathBuf::from("a.png"), None);
        book.want([a.clone()]);
        book.made(&a, Some(PathBuf::from("cache/old.jpg")));
        // The screen reloads: the file may have changed under its name.
        assert_eq!(book.want([a.clone()]), vec![a.clone()]);
        assert_eq!(
            book.slot(Some(&a)),
            MiniatureSlot::Ready(Path::new("cache/old.jpg"))
        );
        book.made(&a, Some(PathBuf::from("cache/new.jpg")));
        assert_eq!(
            book.slot(Some(&a)),
            MiniatureSlot::Ready(Path::new("cache/new.jpg"))
        );
        // Gone since: back to the placeholder.
        book.want([a.clone()]);
        book.made(&a, None);
        assert_eq!(book.slot(Some(&a)), MiniatureSlot::Placeholder);
    }

    #[test]
    fn the_worker_makes_a_real_miniature_once_on_the_open_projects_shelf() {
        let dir = tempfile::tempdir().unwrap();
        let picture = dir.path().join("scene-1.png");
        image::RgbaImage::from_pixel(1080, 1920, image::Rgba([200, 60, 40, 255]))
            .save(&picture)
            .unwrap();
        let cache = Arc::new(bardo_storage::LocalMiniatures::new(
            bardo_storage::miniatures_dir(&dir.path().join("local")),
        ));
        let worker = MiniatureWorker {
            cache: cache as _,
            shelf: MiniatureShelf::Loose,
            media: Arc::new(crate::editor::testing::FakeMedia::default()),
        };
        let made = worker.miniature(&picture).unwrap();
        assert!(made.starts_with(dir.path().join("local/cache/miniatures/loose")));
        // A JPEG, far smaller than the picture it stands for.
        let bytes = std::fs::read(&made).unwrap();
        assert_eq!(bytes[..2], [0xff, 0xd8]);
        assert_eq!(worker.miniature(&picture), Some(made));
        assert_eq!(worker.miniature(&dir.path().join("gone.png")), None);
    }

    /// Issue #408: a miniature follows the interface size, so the cache
    /// holds one large enough for the largest slot of any style at the
    /// largest size on a display scaled to 150%.
    #[test]
    fn the_cache_holds_the_largest_slot_at_the_largest_interface_size() {
        use bardo_domain::{Accent, Density, InterfaceSize, UiStyle, UiTheme};

        use crate::appearance::{MiniatureSlots, resolve_at};

        let display = 1.5;
        let (wide, high) = bardo_media::MINIATURE_BOX;
        for style in UiStyle::ALL.iter().copied() {
            for density in Density::ALL {
                let look = resolve_at(
                    style,
                    UiTheme::Paper,
                    Accent::Automatic,
                    None,
                    density,
                    InterfaceSize::Largest,
                );
                let row = look.miniatures.in_row(look.sizes.row_miniature);
                for slot in [look.miniatures.featured, row] {
                    let drawn = slot * look.rem / crate::REM * display;
                    assert!(drawn <= high as f32, "{style} {density:?}: {drawn}");
                    assert!(
                        MiniatureSlots::width(slot) * look.rem / crate::REM * display
                            <= wide as f32
                    );
                }
            }
        }
    }
}
