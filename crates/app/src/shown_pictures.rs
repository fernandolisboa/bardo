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
    AspectRatio, CharacterPictures, ContentLanguage, Graphics, LEVELS_PER_SECOND, MissingPicture,
    MouthStep, Narration, PictureShown, PosePicture, PosePictureId, PoseSheet, PoseSheetId,
    PosedCharacter, ProjectFiles, ProjectId, RepositoryError, Scene, SceneTrack, SceneVoice,
    SceneWords, SheetNow, ShownKind, ShownPart, ShownPicture, SpokenWord, Timeline, VideoItem,
    VideoProjectId, WorldItemId, mouth_steps, pictures_shown, poses_on_screen,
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

/// What `character` is drawn from with the pictures `shown`, in a scene
/// that plays `start` to `end` of `narration`.
fn track_of(
    character: &PosedCharacter,
    shown: &[PictureShown],
    (narration, words): (Option<&Narration>, &SceneWords),
    (start, end): (Duration, Duration),
) -> FoundTrack {
    let pictures = CharacterPictures::of(character, shown)?;
    let voice = narration
        .filter(|_| character.speaks)
        .map(|narration| SceneVoice {
            file: narration.audio_file.clone(),
            start,
            words: (!narration.words.as_slice().is_empty())
                .then(|| SpokenWord::heard(narration.text.as_str(), &narration.words, start, end)),
        });
    let poses = poses_on_screen(character, words, end.saturating_sub(start));
    Ok(SceneTrack::new(poses, pictures, voice))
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
        Ok(track_of(
            character,
            &shown,
            (narration, words),
            (start, end),
        ))
    }

    /// The bytes of a picture a scene shows.
    pub(crate) fn read_shown(&self, picture: &ShownPicture) -> Result<Vec<u8>, String> {
        let folder = self.folder(picture.project);
        self.files
            .read(&folder, &picture.file)
            .map_err(|error| error.to_string())
    }

    /// Whether the file of a picture a scene shows can be opened. Asked each
    /// time the stage is read, so the file is not read whole.
    fn has_shown(&self, picture: &ShownPicture) -> bool {
        let folder = self.folder(picture.project);
        self.files.opens(&folder, &picture.file)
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

    /// How many composed scenes, in videos that are not archived, keeping
    /// `pictures` of `sheet` composes again (#826): those that show one of
    /// them, in a linked copy too, unless their video keeps what it went out
    /// with. Pictures that no longer wait count for nothing.
    pub fn scenes_a_pose_changes(
        &self,
        character: WorldItemId,
        sheet: PoseSheetId,
        pictures: &[PosePictureId],
    ) -> Result<usize, RepositoryError> {
        let book = &self.world_book;
        let Some(sheet) = book.pose_sheet(character, sheet)? else {
            return Ok(0);
        };
        let new: Vec<&PosePicture> = (pictures.iter())
            .filter_map(|id| sheet.picture(*id).filter(|picture| picture.is_waiting()))
            .collect();
        if new.is_empty() {
            return Ok(0);
        }
        let videos = book.shown.videos_showing(ShownPart::Sheet(sheet.id))?;
        let mut scenes = 0;
        for used in videos.into_iter().filter(|used| !used.archived) {
            let Some(plan) = self.scene_plans.scene_plan(used.video)? else {
                continue;
            };
            let narration = self.narrations.narration(used.video)?;
            let held = book.shown.held_pictures(used.video)?;
            for scene in plan.scenes() {
                let Some(shows) = character_of(scene) else {
                    continue;
                };
                let now = book.shown.character_pictures(used.video, shows)?;
                let Some(own) = self.sheet_shown(shows, &now, &sheet)? else {
                    continue;
                };
                let (project, owner) = match now.first() {
                    Some(first) => (first.picture.project, first.picture.owner),
                    None => continue,
                };
                let sheet = (new.iter()).fold(own, |sheet, picture| sheet.with_in_use(picture));
                let backdrop = (now.iter())
                    .map(|shown| &shown.picture)
                    .find(|picture| matches!(picture.kind, ShownKind::Backdrop(_)))
                    .cloned();
                let known: Vec<ShownPicture> =
                    now.iter().map(|shown| shown.picture.clone()).collect();
                let sheet = SheetNow {
                    sheet: &sheet,
                    owner,
                    project,
                };
                let then = pictures_shown(shows, Some(&sheet), backdrop, &held, &known);
                let words = crate::composed_scenes::scene_words(narration.as_ref(), scene);
                // Whatever the graphics are: only the pictures differ.
                let drawn = |shown: &[PictureShown]| {
                    let said = (narration.as_ref(), &words);
                    let track = track_of(shows, shown, said, (scene.start, scene.end)).ok()?;
                    scene.wanted_fingerprint(
                        &Graphics::default(),
                        AspectRatio::Vertical,
                        ContentLanguage::default(),
                        &words,
                        Some(&track),
                    )
                };
                scenes += usize::from(drawn(&now) != drawn(&then));
            }
        }
        Ok(scenes)
    }

    /// The sheet `character` shows, when it is `sheet` or the one a linked
    /// copy has of it.
    fn sheet_shown(
        &self,
        character: &PosedCharacter,
        now: &[PictureShown],
        sheet: &PoseSheet,
    ) -> Result<Option<PoseSheet>, RepositoryError> {
        if character.sheet == sheet.id {
            return Ok(Some(sheet.clone()));
        }
        let copy = (now.iter())
            .filter(|shown| matches!(shown.picture.kind, ShownKind::Pose { .. }))
            .find_map(|shown| shown.picture.item)
            .filter(|item| self.world_book.original_of(*item) == Some(sheet.character));
        let Some(copy) = copy else {
            return Ok(None);
        };
        let own = self.world_book.pose_sheet(copy, character.sheet)?;
        Ok(own.filter(|own| own.look == sheet.look))
    }

    /// Whether the clip of character's `scene` and the narration part ways
    /// where `item` of `timeline` plays it, so that its mouth does not
    /// follow the voice there.
    pub(crate) fn mouth_is_apart(
        &self,
        video: VideoProjectId,
        scene: &Scene,
        narration: Option<&Narration>,
        (timeline, item): (&Timeline, &VideoItem),
    ) -> Result<bool, RepositoryError> {
        let (Some(character), Some(narration)) = (character_of(scene), narration) else {
            return Ok(false);
        };
        let words = crate::composed_scenes::scene_words(Some(narration), scene);
        let track = self.world_book.track(
            video,
            character,
            (Some(narration), &words),
            (scene.start, scene.end),
        )?;
        // No mouth of its poses moves.
        if track.map_or(true, |track| track.voice.is_none()) {
            return Ok(false);
        }
        let played: Vec<_> = (timeline.narration().iter())
            .filter(|audio| audio.file == narration.audio_file)
            .map(|audio| (audio.at, audio.start, audio.duration))
            .collect();
        let words = narration.words.as_slice();
        let spoken: Vec<_> = words.iter().map(|word| (word.start, word.end)).collect();
        Ok(bardo_domain::mouth_is_apart(
            (scene.start, item.start),
            (item.at, item.duration),
            &played,
            (!spoken.is_empty()).then_some(&spoken),
        ))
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
            let files = |pictures: Vec<PictureShown>| -> Vec<String> {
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
                .any(|picture| !self.world_book.has_shown(picture))
                .then_some(MissingPicture::File),
        })
    }
}

#[cfg(test)]
pub(crate) mod tests;
