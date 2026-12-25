//! The World's pictures that composed scenes show (#825,
//! docs/spec/posed-characters.md § *When pictures change*): a character's
//! poses and mouths, and the places behind it.
//!
//! What is shown is a record of its own, made the first time a scene shows
//! a picture and never changed after. Scenes, renders and videos that went
//! out are linked to it, so a picture that left the World (**retired**)
//! stays on disk while anything shows it.

use std::time::Duration;

use crate::{
    ChannelId, Look, Mouth, MouthPatch, PoseAt, PoseKey, PosePictureId, PoseSheet, PoseSheetId,
    PoseSlot, PosedCharacter, ProfileId, ProjectId, ReferencePictureId, RepositoryError,
    SpokenWord, VideoProjectId, WorldItemId, WorldItemUse,
};

uuid_id!(
    /// Identifies the record of a picture shown.
    ShownPictureId
);

/// Where the sheet's first pose stands, in this picture's own pixels: a
/// pose is laid so that its head sits where the first one's does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PoseStand {
    pub head_top: i32,
    pub head_middle: i32,
    /// The row under the figure's last one.
    pub bottom: i32,
}

/// What a shown picture is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShownKind {
    /// A place's reference picture.
    Backdrop(ReferencePictureId),
    Pose {
        picture: PosePictureId,
        sheet: PoseSheetId,
        pose: PoseKey,
        stand: PoseStand,
        /// Whether the sheet's look reads as a photograph.
        photographic: bool,
    },
    Mouth {
        picture: PosePictureId,
        sheet: PoseSheetId,
        pose: PoseKey,
        mouth: Mouth,
        /// The pose's picture it is a patch of.
        of: PosePictureId,
        patch: MouthPatch,
    },
}

/// A picture of the World as a scene shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownPicture {
    pub id: ShownPictureId,
    pub owner: ProfileId,
    /// Whose World folder holds the file: a project's, or the global
    /// library's.
    pub project: Option<ProjectId>,
    /// The character or place it is of, while it exists.
    pub item: Option<WorldItemId>,
    pub file: String,
    pub kind: ShownKind,
}

impl ShownPicture {
    fn pose(&self) -> Option<(PoseSheetId, PoseKey, PosePictureId)> {
        match &self.kind {
            ShownKind::Pose {
                picture,
                sheet,
                pose,
                ..
            } => Some((*sheet, *pose, *picture)),
            _ => None,
        }
    }

    fn mouth_of(&self, pose: PosePictureId) -> Option<Mouth> {
        match &self.kind {
            ShownKind::Mouth { of, mouth, .. } if *of == pose => Some(*mouth),
            _ => None,
        }
    }

    /// Whether it is a pose of a sheet that reads as a photograph.
    pub fn is_photographic(&self) -> bool {
        matches!(
            self.kind,
            ShownKind::Pose {
                photographic: true,
                ..
            }
        )
    }

    /// Whether both say the same of the same picture.
    pub fn same(&self, other: &Self) -> bool {
        (self.project, &self.file, &self.kind) == (other.project, &other.file, &other.kind)
    }
}

/// A picture something shows. `speaking` says the pose was shown with a
/// mouth that may move, whatever mouths it had: a mouth drawn later does
/// not change what went out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureShown {
    pub picture: ShownPicture,
    pub speaking: bool,
}

/// A link to a picture shown, as a render keeps it from the moment it is
/// queued.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShownLink {
    pub picture: ShownPictureId,
    pub speaking: bool,
}

impl From<&PictureShown> for ShownLink {
    fn from(shown: &PictureShown) -> Self {
        Self {
            picture: shown.picture.id,
            speaking: shown.speaking,
        }
    }
}

/// Whether a sheet in `look` reads as a photograph. The channel's notes
/// and a learned look do, since Bardo cannot tell.
pub fn photographic_sheet(look: &Look) -> bool {
    match look {
        Look::Style(style) => style.is_photographic(),
        Look::Notes { .. } | Look::Learned(_) => true,
    }
}

/// A character's sheet as it is in the World now.
#[derive(Debug, Clone)]
pub struct SheetNow<'a> {
    pub sheet: &'a PoseSheet,
    pub owner: ProfileId,
    pub project: Option<ProjectId>,
}

impl SheetNow<'_> {
    fn picture(&self, file: &str, kind: ShownKind) -> ShownPicture {
        ShownPicture {
            id: ShownPictureId::new(),
            owner: self.owner,
            project: self.project,
            item: Some(self.sheet.character),
            file: file.to_owned(),
            kind,
        }
    }

    /// The kept picture of `pose`.
    fn pose(&self, pose: PoseKey) -> Option<ShownPicture> {
        let first = self.sheet.first()?.drawing()?.measure;
        let kept = self.sheet.kept(PoseSlot::pose(pose))?;
        let drawing = kept.drawing()?;
        let measure = drawing.measure;
        // Only a small difference is drift. A head further away than that
        // is where the drawing put it (a figure that leans, one drawn at
        // another size), and moving it would lift it off the ground.
        // The provider may answer with a picture of another size: the first
        // pose's numbers are read in this one's pixels.
        let scaled = |of_first: u32, side: u32, first_side: u32| {
            let scaled = u64::from(of_first) * u64::from(side) / u64::from(first_side.max(1));
            u32::try_from(scaled).unwrap_or(u32::MAX)
        };
        let down = |of_first: u32| scaled(of_first, measure.height, first.height);
        let aligned = |own: u32, first: u32, side: u32| {
            let near =
                f64::from(own.abs_diff(first)) <= f64::from(side) * crate::FigureMeasure::TOLERANCE;
            i32::try_from(if near { own } else { first }).unwrap_or(i32::MAX)
        };
        let head_top = aligned(measure.head_top, down(first.head_top), measure.height);
        let middle = scaled(first.head_middle, measure.width, first.width);
        let stand = PoseStand {
            head_top,
            head_middle: aligned(measure.head_middle, middle, measure.width),
            bottom: head_top
                .saturating_add_unsigned(down(first.bottom.saturating_sub(first.head_top))),
        };
        Some(self.picture(
            &drawing.file,
            ShownKind::Pose {
                picture: kept.id,
                sheet: self.sheet.id,
                pose,
                stand,
                photographic: photographic_sheet(&self.sheet.look),
            },
        ))
    }

    /// The kept mouths of `pose`, those that change something of it.
    fn mouths(&self, pose: PoseKey) -> Vec<ShownPicture> {
        let Some(of) = self.sheet.kept(PoseSlot::pose(pose)) else {
            return Vec::new();
        };
        Mouth::ALL
            .into_iter()
            .filter_map(|mouth| {
                let kept = self.sheet.kept(PoseSlot::mouth(pose, mouth))?;
                let drawing = kept.drawing()?;
                Some(self.picture(
                    &drawing.file,
                    ShownKind::Mouth {
                        picture: kept.id,
                        sheet: self.sheet.id,
                        pose,
                        mouth,
                        of: of.id,
                        patch: drawing.mouth?.patch?,
                    },
                ))
            })
            .collect()
    }
}

/// The pictures a character's scene shows, by this order for each pose:
/// what the video keeps since it went out, the sheet's own picture now,
/// the last one the sheet had there, and the sheet's first pose, so a
/// scene never loses its character to a pose that is gone.
///
/// `held` is what the video keeps; `known` every record of the sheet and
/// of the backdrop, the newest first; `backdrop` the place's picture as it
/// is now. What cannot be found is left out, and [`CharacterPictures::of`]
/// says so.
pub fn pictures_shown(
    character: &PosedCharacter,
    sheet: Option<&SheetNow<'_>>,
    backdrop: Option<ShownPicture>,
    held: &[PictureShown],
    known: &[ShownPicture],
) -> Vec<PictureShown> {
    let is = |picture: &ShownPicture, wanted: PoseKey| {
        picture
            .pose()
            .is_some_and(|(sheet, pose, _)| sheet == character.sheet && pose == wanted)
    };
    let mut shown: Vec<PictureShown> = Vec::new();
    let find = |pose: PoseKey| -> Option<(ShownPicture, Vec<ShownPicture>)> {
        if let Some(kept) = held.iter().find(|held| is(&held.picture, pose)) {
            let (.., id) = kept.picture.pose()?;
            let now = sheet.filter(|now| {
                now.sheet
                    .kept(PoseSlot::pose(pose))
                    .is_some_and(|picture| picture.id == id)
            });
            let mouths = match (kept.speaking, now) {
                (true, _) => held
                    .iter()
                    .filter(|held| held.picture.mouth_of(id).is_some())
                    .map(|held| held.picture.clone())
                    .collect(),
                (false, Some(now)) => now.mouths(pose),
                (false, None) => Vec::new(),
            };
            return Some((kept.picture.clone(), mouths));
        }
        if let Some(now) = sheet
            && let Some(picture) = now.pose(pose)
        {
            return Some((picture, now.mouths(pose)));
        }
        let last = known.iter().find(|picture| is(picture, pose))?;
        let (.., id) = last.pose()?;
        let mouths = Mouth::ALL
            .into_iter()
            .filter_map(|mouth| {
                known
                    .iter()
                    .find(|picture| picture.mouth_of(id) == Some(mouth))
                    .cloned()
            })
            .collect();
        Some((last.clone(), mouths))
    };
    for wanted in &character.poses {
        let Some((picture, mouths)) = find(wanted.pose).or_else(|| find(PoseKey::Rest)) else {
            continue;
        };
        if shown.iter().any(|other| other.picture.same(&picture)) {
            continue;
        }
        shown.push(PictureShown {
            picture,
            speaking: character.speaks,
        });
        if character.speaks {
            shown.extend(mouths.into_iter().map(|picture| PictureShown {
                picture,
                speaking: true,
            }));
        }
    }
    if let Some(wanted) = character.backdrop {
        let of = |picture: &&ShownPicture| picture.kind == ShownKind::Backdrop(wanted);
        shown.extend(
            backdrop
                .filter(|picture| of(&picture))
                .or_else(|| known.iter().find(of).cloned())
                .map(|picture| PictureShown {
                    picture,
                    speaking: false,
                }),
        );
    }
    shown
}

/// What of `shown` a video that goes out adds to what it `held`: what it
/// does not hold yet, and never another picture for a pose it holds.
pub fn newly_held(held: &[PictureShown], shown: &[PictureShown]) -> Vec<PictureShown> {
    let mut all = held.to_vec();
    let mut added: Vec<PictureShown> = Vec::new();
    // A pose goes before its mouths, which are held only with it.
    let (mouths, others): (Vec<_>, Vec<_>) = shown
        .iter()
        .partition(|shown| matches!(shown.picture.kind, ShownKind::Mouth { .. }));
    let mut opened: Vec<PosePictureId> = Vec::new();
    for shown in others {
        let before = all.iter().find(|held| match &shown.picture.kind {
            ShownKind::Pose { .. } => match (held.picture.pose(), shown.picture.pose()) {
                (Some((sheet, pose, _)), Some((other, wanted, _))) => {
                    (sheet, pose) == (other, wanted)
                }
                _ => false,
            },
            kind => held.picture.kind == *kind,
        });
        let new = match before {
            None => Some(shown.clone()),
            // The same pose, seen speaking for the first time.
            Some(held)
                if shown.speaking
                    && !held.speaking
                    && held.picture.pose() == shown.picture.pose() =>
            {
                Some(PictureShown {
                    picture: held.picture.clone(),
                    speaking: true,
                })
            }
            Some(_) => None,
        };
        if let Some(new) = new {
            opened.extend(
                new.picture
                    .pose()
                    .filter(|_| new.speaking)
                    .map(|(.., id)| id),
            );
            all.retain(|held| held.picture.id != new.picture.id);
            all.push(new.clone());
            added.push(new);
        }
    }
    added.extend(
        mouths
            .into_iter()
            .filter(|mouth| match &mouth.picture.kind {
                ShownKind::Mouth { of, .. } => opened.contains(of),
                _ => false,
            })
            .cloned(),
    );
    added
}

/// What a character's scene cannot be drawn without.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
pub enum MissingPicture {
    /// The sheet is gone, or has no first pose.
    #[error("the character's sheet has no picture to show")]
    Sheet,
    #[error("the place's picture is gone")]
    Backdrop,
    /// The record is there and its file is not, or its folder.
    #[error("a picture's file cannot be read")]
    File,
}

/// A pose as it is drawn, with the mouths laid over it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PosePictures {
    pub picture: ShownPicture,
    pub stand: PoseStand,
    /// Empty when the character does not speak.
    pub mouths: Vec<(Mouth, MouthPatch, ShownPicture)>,
}

/// The pictures of a character's scene, by what shows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterPictures {
    pub poses: Vec<(PoseKey, PosePictures)>,
    pub backdrop: Option<ShownPicture>,
}

impl CharacterPictures {
    /// Sorts what [`pictures_shown`] found by the poses `character` asks
    /// for, or says what is missing.
    pub fn of(character: &PosedCharacter, shown: &[PictureShown]) -> Result<Self, MissingPicture> {
        let find = |wanted: PoseKey| {
            shown.iter().find_map(|shown| match &shown.picture.kind {
                ShownKind::Pose {
                    picture,
                    pose,
                    stand,
                    ..
                } if *pose == wanted => Some((&shown.picture, *picture, *stand)),
                _ => None,
            })
        };
        let mut poses: Vec<(PoseKey, PosePictures)> = Vec::new();
        for wanted in &character.poses {
            if poses.iter().any(|(pose, _)| *pose == wanted.pose) {
                continue;
            }
            let (picture, id, stand) = find(wanted.pose)
                .or_else(|| find(PoseKey::Rest))
                .ok_or(MissingPicture::Sheet)?;
            let mouths = shown
                .iter()
                .filter_map(|shown| match &shown.picture.kind {
                    ShownKind::Mouth {
                        of, mouth, patch, ..
                    } if *of == id && character.speaks => {
                        Some((*mouth, *patch, shown.picture.clone()))
                    }
                    _ => None,
                })
                .collect();
            poses.push((
                wanted.pose,
                PosePictures {
                    picture: picture.clone(),
                    stand,
                    mouths,
                },
            ));
        }
        let backdrop = match character.backdrop {
            None => None,
            Some(wanted) => Some(
                shown
                    .iter()
                    .find(|shown| shown.picture.kind == ShownKind::Backdrop(wanted))
                    .map(|shown| shown.picture.clone())
                    .ok_or(MissingPicture::Backdrop)?,
            ),
        };
        Ok(Self { poses, backdrop })
    }

    pub fn pose(&self, key: PoseKey) -> Option<&PosePictures> {
        self.poses
            .iter()
            .find_map(|(pose, pictures)| (*pose == key).then_some(pictures))
    }
}

/// What moves a mouth: the narration's file, where the scene starts in it
/// and the words heard there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneVoice {
    /// The audio file's name in the video's folder.
    pub file: String,
    pub start: Duration,
    /// `None` for a narration with no word timings: its loudness moves the
    /// mouth alone.
    pub words: Option<Vec<SpokenWord>>,
}

/// What a character's clip is drawn from beside its composition: the poses
/// on screen, their pictures and the voice that moves the mouth.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneTrack {
    pub poses: Vec<PoseAt>,
    pub pictures: CharacterPictures,
    /// `None` when no mouth moves in the scene.
    pub voice: Option<SceneVoice>,
}

impl SceneTrack {
    pub fn new(
        poses: Vec<PoseAt>,
        mut pictures: CharacterPictures,
        voice: Option<SceneVoice>,
    ) -> Self {
        // A pose no word brings on takes no part in the clip.
        pictures
            .poses
            .retain(|(key, _)| poses.iter().any(|shown| shown.pose == *key));
        let moves = pictures
            .poses
            .iter()
            .any(|(_, pose)| !pose.mouths.is_empty());
        let voice = voice
            .filter(|voice| moves && voice.words.as_ref().is_none_or(|words| !words.is_empty()));
        Self {
            poses,
            pictures,
            voice,
        }
    }

    /// Every picture the clip reads.
    pub fn files(&self) -> impl Iterator<Item = &ShownPicture> {
        let voiced = self.voice.is_some();
        self.pictures
            .poses
            .iter()
            .flat_map(move |(_, pose)| {
                std::iter::once(&pose.picture).chain(
                    pose.mouths
                        .iter()
                        .filter(move |_| voiced)
                        .map(|(.., picture)| picture),
                )
            })
            .chain(self.pictures.backdrop.as_ref())
    }

    /// Its part of the clip's fingerprint. A file is known by its name:
    /// one is never written again under a name already used.
    pub(crate) fn code(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        for shown in &self.poses {
            let Some(pose) = self.pictures.pose(shown.pose) else {
                continue;
            };
            let PoseStand {
                head_top,
                head_middle,
                bottom,
            } = pose.stand;
            parts.push(format!(
                "pose {} {} {head_top} {head_middle} {bottom}",
                shown.at.as_millis(),
                pose.picture.file
            ));
            if self.voice.is_some() {
                parts.extend(pose.mouths.iter().map(|(mouth, patch, picture)| {
                    format!(
                        "mouth {} {} {} {} {} {}",
                        mouth.code(),
                        picture.file,
                        patch.x,
                        patch.y,
                        patch.width,
                        patch.height
                    )
                }));
            }
        }
        parts.extend(
            self.pictures
                .backdrop
                .as_ref()
                .map(|picture| format!("backdrop {}", picture.file)),
        );
        if let Some(voice) = &self.voice {
            parts.push(format!("voice {} {}", voice.file, voice.start.as_millis()));
            parts.extend(
                voice
                    .words
                    .iter()
                    .flatten()
                    .map(|word| format!("word {} {} {}", word.start, word.end, word.text)),
            );
        }
        parts.join("\n")
    }
}

/// What of the World a user asks to take out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShownPart {
    /// A character or a place, by its own scenes alone: its linked copies
    /// stay, as items of their own.
    Item(WorldItemId),
    /// A sheet, in the linked copies too, which lose it with the original.
    Sheet(PoseSheetId),
    /// A pose of a sheet with its mouths, in the linked copies too.
    Pose(PoseSheetId, PoseKey),
    /// A mouth of a pose, in the linked copies too.
    Mouth(PoseSheetId, PoseKey, Mouth),
}

/// The pictures scenes, renders and videos that went out show. Scenes are
/// linked by whoever saves them, in the same write.
pub trait ShownPictureRepository: Send + Sync {
    /// What `character` shows in a scene of `video`, by the records there
    /// are; see [`pictures_shown`].
    fn character_pictures(
        &self,
        video: VideoProjectId,
        character: &PosedCharacter,
    ) -> Result<Vec<PictureShown>, RepositoryError>;

    /// What `character` would show if the video kept nothing.
    fn current_pictures(
        &self,
        video: VideoProjectId,
        character: &PosedCharacter,
    ) -> Result<Vec<PictureShown>, RepositoryError>;

    /// What the video's scenes are linked to, by scene.
    fn scenes_show(
        &self,
        video: VideoProjectId,
    ) -> Result<Vec<(usize, ShownLink)>, RepositoryError>;

    /// What the video keeps since it went out.
    fn held_pictures(&self, video: VideoProjectId) -> Result<Vec<PictureShown>, RepositoryError>;

    /// Keeps `shown` for the video that goes out, by [`newly_held`], and
    /// links its scenes again. One whose record is gone is left out.
    fn hold_pictures(
        &self,
        video: VideoProjectId,
        shown: &[ShownLink],
    ) -> Result<(), RepositoryError>;

    /// Forgets what the video keeps, and links its scenes to what they
    /// show now.
    fn let_pictures_go(&self, video: VideoProjectId) -> Result<(), RepositoryError>;

    /// The videos whose scenes show `part`, archived ones too.
    fn videos_showing(&self, part: ShownPart) -> Result<Vec<WorldItemUse>, RepositoryError>;

    /// Whether a composed scene of the channel shows a picture of an item
    /// `project` owns.
    fn channel_shows_items_of(
        &self,
        channel: ChannelId,
        project: ProjectId,
    ) -> Result<bool, RepositoryError>;

    /// Whether a record names `file` in the World folder of `project`.
    fn is_shown_file(
        &self,
        project: Option<ProjectId>,
        file: &str,
    ) -> Result<bool, RepositoryError>;

    /// The records nothing is linked to any more. None while a render
    /// waits or runs, which may be about to link to one.
    fn unlinked_pictures(&self, owner: ProfileId) -> Result<Vec<ShownPicture>, RepositoryError>;

    /// Removes the record if nothing is linked to it, and says whether its
    /// file has no other use.
    fn forget_shown(&self, picture: &ShownPicture) -> Result<bool, RepositoryError>;
}

#[cfg(test)]
#[path = "shown_picture_tests.rs"]
mod tests;
