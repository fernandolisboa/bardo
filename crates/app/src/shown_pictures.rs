//! The World's pictures composed scenes show (#825,
//! docs/spec/posed-characters.md § *When pictures change*): what a posed
//! character's clip is drawn from, the files that stay on disk while
//! anything shows them, and the scenes composed again when a picture
//! changes.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bardo_domain::{
    CharacterPictures, LEVELS_PER_SECOND, MissingPicture, MouthStep, Narration, PosedCharacter,
    ProjectFiles, ProjectId, RepositoryError, Scene, SceneTrack, SceneVoice, SceneWords, ShownPart,
    ShownPicture, SpokenWord, VideoProjectId, mouth_steps, poses_on_screen,
};
use bardo_media::MediaEngine;
use bardo_media::composed::{BadPicture, ComposeError, Figure, RenderError};

use crate::Bardo;
use crate::world::WorldBook;

/// The character a composed scene shows, if its design is that one.
pub(crate) fn character_of(scene: &Scene) -> Option<&PosedCharacter> {
    scene
        .composition()
        .filter(|_| scene.is_composed_scene())?
        .composition()?
        .character()
}

/// How loud the last narration a mouth moved with is: a video's scenes are
/// composed one after another, and each reads the same file. An audio file
/// is never written again under its name.
#[derive(Default)]
pub(crate) struct VoiceLevels(Mutex<Option<(PathBuf, Arc<Vec<f32>>)>>);

impl VoiceLevels {
    fn of(&self, media: &dyn MediaEngine, path: &Path) -> Result<Arc<Vec<f32>>, ComposeError> {
        let mut last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((read, levels)) = &*last
            && read == path
        {
            return Ok(levels.clone());
        }
        let levels = Arc::new(media.speech_levels(path, LEVELS_PER_SECOND)?);
        *last = Some((path.to_owned(), levels.clone()));
        Ok(levels)
    }
}

/// What a character's scene is drawn from, or what is missing.
pub(crate) type FoundTrack = Result<SceneTrack, MissingPicture>;

/// Where the files of a scene's track are read.
#[derive(Clone)]
pub(crate) struct TrackSource {
    pub book: WorldBook,
    pub video: VideoProjectId,
}

impl fmt::Debug for TrackSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TrackSource")
            .field("video", &self.video)
            .finish_non_exhaustive()
    }
}

/// Why a clip whose pictures are not all there cannot be drawn.
pub(crate) fn missing(missing: MissingPicture) -> ComposeError {
    ComposeError::Render(RenderError::Picture(BadPicture {
        file: "of the character".into(),
        reason: missing.to_string(),
    }))
}

impl TrackSource {
    /// The pictures of `character` as `track` shows them in `shape`,
    /// `texts` beside it, with its mouth at each of `mouth`.
    pub(crate) fn figure(
        &self,
        character: &PosedCharacter,
        track: &SceneTrack,
        texts: bool,
        shape: bardo_domain::FrameShape,
        mouth: &[MouthStep],
    ) -> Result<Figure, ComposeError> {
        Ok(Figure::new(
            character,
            track,
            texts,
            shape,
            mouth,
            &|picture| self.book.read_shown(picture),
        )?)
    }

    /// The mouth through a scene `length` long, by the words and the
    /// loudness of the narration in the video's folder.
    pub(crate) fn mouth(
        &self,
        media: &dyn MediaEngine,
        files: &dyn ProjectFiles,
        track: &SceneTrack,
        length: Duration,
    ) -> Result<Vec<MouthStep>, ComposeError> {
        let Some(voice) = &track.voice else {
            return Ok(Vec::new());
        };
        let levels = self
            .book
            .voice
            .of(media, &files.path(self.video, &voice.file))?;
        let first = voice.start.as_millis() * u128::from(LEVELS_PER_SECOND) / 1_000;
        let heard = usize::try_from(first)
            .ok()
            .and_then(|first| levels.get(first..))
            .unwrap_or_default();
        Ok(mouth_steps(voice.words.as_deref(), heard, length))
    }
}

impl WorldBook {
    /// What `character` is drawn from in a scene of `video` that plays
    /// `start` to `end` of `narration`.
    pub(crate) fn track(
        &self,
        video: VideoProjectId,
        character: &PosedCharacter,
        (narration, words): (Option<&Narration>, &SceneWords),
        (start, end): (Duration, Duration),
    ) -> Result<FoundTrack, RepositoryError> {
        let shown = self.shown.character_pictures(video, character)?;
        let pictures = match CharacterPictures::of(character, &shown) {
            Ok(pictures) => pictures,
            Err(missing) => return Ok(Err(missing)),
        };
        let voice = narration
            .filter(|_| character.speaks)
            .map(|narration| SceneVoice {
                file: narration.audio_file.clone(),
                start,
                words: (!narration.words.as_slice().is_empty()).then(|| {
                    SpokenWord::heard(narration.text.as_str(), &narration.words, start, end)
                }),
            });
        let poses = poses_on_screen(character, words, end.saturating_sub(start));
        Ok(Ok(SceneTrack::new(poses, pictures, voice)))
    }

    /// The bytes of a picture a scene shows.
    pub(crate) fn read_shown(&self, picture: &ShownPicture) -> Result<Vec<u8>, String> {
        let folder = self.folder(picture.project);
        self.files
            .read(&folder, &picture.file)
            .map_err(|error| error.to_string())
    }

    /// Removes `files`, which `owner`'s World has no more use for, but
    /// those a scene, a render or a video that went out still shows: they
    /// go with the last of these. The one way a picture's file leaves the
    /// World.
    pub(crate) fn erase<'a>(
        &self,
        owner: Option<ProjectId>,
        files: impl IntoIterator<Item = &'a str>,
    ) {
        let folder = self.folder(owner);
        for file in files {
            match self.shown.is_shown_file(owner, file) {
                Ok(false) => {
                    // A file that will not go only costs disk space.
                    let _ = self.files.remove(&folder, file);
                }
                Ok(true) => {}
                Err(error) => {
                    tracing::warn!("could not tell whether a world picture is shown: {error}");
                }
            }
        }
        self.sweep_shown();
    }

    /// Lets go of the pictures nothing shows any more, with the files the
    /// World does not use either. One whose folder is away waits for it.
    pub(crate) fn sweep_shown(&self) {
        let left = match self.shown.unlinked_pictures(self.owner) {
            Ok(left) => left,
            Err(error) => {
                tracing::warn!("could not look for pictures no scene shows: {error}");
                return;
            }
        };
        for picture in left {
            let folder = self.folder(picture.project);
            if !self.reachable(&folder) {
                continue;
            }
            match self.shown.forget_shown(&picture) {
                Ok(true) => {
                    let _ = self.files.remove(&folder, &picture.file);
                }
                Ok(false) => {}
                Err(error) => tracing::warn!("could not forget a picture: {error}"),
            }
        }
    }

    /// The titles of the videos, archived ones left out, whose composed
    /// scenes show `part`.
    pub(crate) fn shown_in(&self, part: ShownPart) -> Result<Vec<String>, RepositoryError> {
        Ok(self
            .shown
            .videos_showing(part)?
            .into_iter()
            .filter(|used| !used.archived)
            .map(|used| used.title)
            .collect())
    }
}

impl Bardo {
    /// Composes again, in the background and for free, the scenes that
    /// show `part` in videos that are not archived, where what they show
    /// changed.
    pub(crate) fn compose_showing(&self, part: ShownPart) {
        match self.world_book.shown.videos_showing(part) {
            Ok(videos) => {
                for used in videos.into_iter().filter(|used| !used.archived) {
                    self.compose_waiting_quietly(used.video);
                }
            }
            Err(error) => tracing::warn!("could not compose a character's scenes again: {error}"),
        }
    }

    /// How many composed scenes of `video` show another picture than they
    /// would if it had kept none when it went out.
    pub(crate) fn scenes_showing_others(
        &self,
        video: VideoProjectId,
    ) -> Result<usize, RepositoryError> {
        let Some(plan) = self.scene_plans.scene_plan(video)? else {
            return Ok(0);
        };
        let shown = &self.world_book.shown;
        let mut others = 0;
        for character in plan.scenes().iter().filter_map(character_of) {
            let files = |pictures: Vec<bardo_domain::PictureShown>| -> Vec<String> {
                pictures
                    .into_iter()
                    .map(|shown| shown.picture.file)
                    .collect()
            };
            let now = files(shown.character_pictures(video, character)?);
            others += usize::from(now != files(shown.current_pictures(video, character)?));
        }
        Ok(others)
    }

    /// What `scene` of `video` cannot be drawn without, if it shows a
    /// character: its record is gone, or a file cannot be read. The scene
    /// keeps the clip it has, and holds a render only when it needs
    /// another.
    pub fn missing_picture(
        &self,
        video: VideoProjectId,
        scene: &Scene,
    ) -> Result<Option<MissingPicture>, RepositoryError> {
        let Some(character) = character_of(scene) else {
            return Ok(None);
        };
        let narration = self.narrations.narration(video)?;
        let words = crate::composed_scenes::scene_words(narration.as_ref(), scene);
        let track = self.world_book.track(
            video,
            character,
            (narration.as_ref(), &words),
            (scene.start, scene.end),
        )?;
        Ok(match track {
            Err(missing) => Some(missing),
            Ok(track) => track
                .files()
                .any(|picture| self.world_book.read_shown(picture).is_err())
                .then_some(MissingPicture::File),
        })
    }
}

#[cfg(test)]
mod tests;
