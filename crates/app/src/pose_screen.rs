//! What the *Pose sheet* section of a World character shows of one look
//! (#824): each pose with its mouths and marks, what can be asked for
//! next, what is being drawn, and what stands in the way. The rules and
//! the job are in [`crate::pose_sheets`]; the screen only draws this.

use std::path::PathBuf;
use std::sync::Arc;

use bardo_domain::{
    Figures, ImageModel, ImageModelRef, Job, JobId, JobState, Look, MAX_POSES, Mouth, MouthPatch,
    OwnPose, OwnPoseError, PoseKey, PosePicture, PosePictureId, PoseSheet, PoseSheetError,
    PoseSheetId, PoseSlot, Provider, WorldFiles, WorldItem, WorldItemId,
};
use bardo_media::pose::{self, PoseFrame};

use crate::jobs::Work;
use crate::pose_sheets::PoseDrawError;
use crate::world::WorldError;
use crate::{Bardo, KeyState, Text};

/// What to look at in a picture. A mark locks nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PoseMark {
    /// It does not stand as the first pose does.
    OtherSize,
    /// It was drawn from a first pose that was replaced since.
    OlderFirstPose,
    /// What changed in it is not one patch where a mouth is.
    DoubtfulMouth,
}

impl PoseMark {
    pub const ALL: [PoseMark; 3] = [
        PoseMark::OtherSize,
        PoseMark::OlderFirstPose,
        PoseMark::DoubtfulMouth,
    ];

    pub fn text(self) -> Text {
        match self {
            PoseMark::OtherSize => Text::PoseMarkOtherSize,
            PoseMark::OlderFirstPose => Text::PoseMarkOlderFirst,
            PoseMark::DoubtfulMouth => Text::PoseMarkMouth,
        }
    }
}

/// One picture of the sheet as the screen shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct PoseView {
    pub picture: PosePicture,
    /// Where its file is; none for one refused or lost.
    pub path: Option<PathBuf>,
    pub marks: Vec<PoseMark>,
}

/// What a place of the sheet holds: the picture in use, and what came of
/// the last request for it, when the user has yet to settle that.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PosePlace {
    pub kept: Option<PoseView>,
    pub waiting: Option<PoseView>,
    /// Refused, or its answer lost.
    pub missing: Option<PoseView>,
}

impl PoseView {
    /// Whether a mouth came back as the pose had it, with nothing to show.
    pub fn is_unchanged(&self) -> bool {
        (self.picture.drawing())
            .and_then(|drawing| drawing.mouth.as_ref())
            .is_some_and(|found| found.patch.is_none())
    }
}

impl PosePlace {
    /// The picture the user can keep here: one that waits with something
    /// to show.
    pub fn to_keep(&self) -> Option<&PoseView> {
        self.waiting.as_ref().filter(|view| !view.is_unchanged())
    }

    pub fn is_empty(&self) -> bool {
        self.kept.is_none() && self.waiting.is_none() && self.missing.is_none()
    }

    /// Its pictures, the one in use first.
    pub fn views(&self) -> impl Iterator<Item = &PoseView> {
        self.kept.iter().chain(&self.waiting).chain(&self.missing)
    }
}

/// One pose of the sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct PoseCard {
    pub key: PoseKey,
    /// The user's own description, for a pose of theirs.
    pub own: Option<OwnPose>,
    pub place: PosePlace,
    /// The mouths it has something of, in the order they open.
    pub mouths: Vec<(Mouth, PosePlace)>,
}

impl PoseCard {
    /// What of it waits to be kept: the pose, then its mouths as they open.
    pub fn to_keep(&self) -> impl Iterator<Item = (PoseSlot, &PoseView)> {
        let own = std::iter::once((PoseSlot::pose(self.key), &self.place));
        let mouths =
            (self.mouths.iter()).map(|(mouth, place)| (PoseSlot::mouth(self.key, *mouth), place));
        own.chain(mouths)
            .filter_map(|(slot, place)| Some((slot, place.to_keep()?)))
    }

    /// Whether a mouth drawn again waits beside the one in use.
    pub fn compares_mouths(&self) -> bool {
        self.mouths
            .iter()
            .any(|(_, place)| place.kept.is_some() && place.waiting.is_some())
    }

    /// The mouths a new picture of this pose takes with it, once kept.
    pub fn mouths_at_stake(&self) -> Vec<PoseSlot> {
        self.mouths
            .iter()
            .filter(|(_, place)| place.kept.is_some() || place.waiting.is_some())
            .map(|(mouth, _)| PoseSlot::mouth(self.key, *mouth))
            .collect()
    }
}

/// The job at work on the character's sheets.
#[derive(Debug, Clone, PartialEq)]
pub struct PoseWork {
    pub job: JobId,
    /// Cancelled, and giving up the request it sent.
    pub stopping: bool,
    /// It draws in the look shown, not in another of the character's.
    pub here: bool,
    /// What it has yet to draw.
    pub left: Vec<PoseSlot>,
    /// How many pictures it was asked for.
    pub total: usize,
}

/// The model that drew a first pose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoseDrawnWith {
    pub model: ImageModelRef,
    /// Nobody has compared it at drawing poses yet (#828).
    pub not_compared: bool,
}

/// The section on a character, in one look.
#[derive(Debug, Clone, PartialEq)]
pub struct PoseScreen {
    pub sheet: Option<PoseSheet>,
    pub poses: Vec<PoseCard>,
    /// A linked copy shows its original's sheets and draws nothing.
    pub linked: bool,
    pub work: Option<PoseWork>,
    /// The last step of this sheet when it ended before its last picture,
    /// and nothing was started since.
    pub stopped: Option<Job>,
    /// The character reads otherwise than when the first pose was drawn.
    pub older_description: bool,
    /// The look is a photographic one of the catalog.
    pub photographic: bool,
    /// The provider whose key is needed to draw.
    pub missing_key: Option<Provider>,
    /// The model poses are drawn with here.
    pub model: Option<ImageModelRef>,
    /// The models the first pose can be drawn with (#828), while none is
    /// kept or the sheet's is no longer offered; the kept one's model draws
    /// the rest. Empty when there is nothing to choose.
    pub models: Vec<ImageModel>,
    /// The user's own choice for pictures, when Bardo does not offer it for
    /// poses.
    pub chosen_model: Option<ImageModelRef>,
    /// The sheet's model, when it is no longer offered.
    pub retired: Option<ImageModelRef>,
    /// What drew the kept first pose, and so the sheet.
    pub drawn_with: Option<PoseDrawnWith>,
    /// What drew the first pose that waits, when keeping it would settle
    /// the sheet on a model it does not have yet.
    pub waiting_with: Option<PoseDrawnWith>,
}

impl PoseScreen {
    pub fn card(&self, key: PoseKey) -> Option<&PoseCard> {
        self.poses.iter().find(|card| card.key == key)
    }

    /// Whether the first pose was kept, which every other step needs.
    pub fn has_first(&self) -> bool {
        self.sheet
            .as_ref()
            .is_some_and(|sheet| sheet.first().is_some())
    }

    /// Whether nothing was asked for in this look yet: the first step.
    pub fn is_blank(&self) -> bool {
        self.card(PoseKey::Rest)
            .is_none_or(|card| card.place.is_empty())
    }

    /// The model to warn of, since nobody has compared it at drawing poses
    /// yet: the one in force while the user can pick it, else the one that
    /// drew the first pose waiting.
    pub fn not_compared(&self) -> Option<&ImageModelRef> {
        let in_force = self.models.iter().find(|model| {
            Some(&model.id) == self.model.as_ref() && model.figures == Some(Figures::NotCompared)
        });
        let waiting = self.waiting_with.as_ref().filter(|with| with.not_compared);
        in_force
            .map(|model| &model.id)
            .or(waiting.map(|with| &with.model))
    }

    /// The model that drew the first pose waiting, when another is picked:
    /// keeping it settles the sheet on that one, not on the one picked.
    pub fn waiting_with_another(&self) -> Option<&PoseDrawnWith> {
        (self.waiting_with.as_ref()).filter(|with| Some(&with.model) != self.model.as_ref())
    }

    /// Whether more may be drawn from the sheet at all.
    pub fn grows(&self) -> bool {
        !self.linked && self.has_first() && self.retired.is_none()
    }

    fn is_drawing(&self, slot: PoseSlot) -> bool {
        self.work
            .as_ref()
            .is_some_and(|work| work.here && work.left.contains(&slot))
    }

    /// How many more poses the sheet takes.
    pub fn room(&self) -> usize {
        MAX_POSES
            - self
                .sheet
                .as_ref()
                .map_or(0, |sheet| sheet.poses().len())
                .min(MAX_POSES)
    }

    /// Whether the user may describe a pose of their own.
    pub fn takes_own_pose(&self) -> bool {
        self.grows() && self.room() > 0
    }

    /// The poses that can be asked for: Bardo's and the user's that are
    /// not there, while the sheet has room.
    pub fn offered_poses(&self) -> Vec<PoseSlot> {
        let Some(sheet) = self.sheet.as_ref().filter(|_| self.grows()) else {
            return Vec::new();
        };
        let known = sheet.poses();
        let listed = PoseKey::LISTED
            .into_iter()
            .filter(|key| *key != PoseKey::Rest);
        let asked: Vec<PoseSlot> = listed
            .chain(sheet.own.iter().map(OwnPose::key))
            .filter(|key| known.contains(key) || self.room() > 0)
            .map(PoseSlot::pose)
            .collect();
        self.not_there(sheet, &asked)
    }

    /// The mouths that can be asked for: those a kept pose lacks.
    pub fn offered_mouths(&self) -> Vec<PoseSlot> {
        let Some(sheet) = self.sheet.as_ref().filter(|_| self.grows()) else {
            return Vec::new();
        };
        let asked: Vec<PoseSlot> = sheet
            .poses()
            .into_iter()
            .filter(|pose| sheet.kept(PoseSlot::pose(*pose)).is_some())
            .flat_map(|pose| Mouth::ALL.map(|mouth| PoseSlot::mouth(pose, mouth)))
            .collect();
        self.not_there(sheet, &asked)
    }

    fn not_there(&self, sheet: &PoseSheet, slots: &[PoseSlot]) -> Vec<PoseSlot> {
        let mut slots = sheet.not_there(slots);
        slots.retain(|slot| !self.is_drawing(*slot));
        slots
    }

    /// Whether `slot` is asked for unless the user leaves it out: the
    /// starting sheet's, and what the user described to have it drawn.
    pub fn is_ticked_at_first(slot: PoseSlot) -> bool {
        match (slot.pose, slot.mouth) {
            (PoseKey::Own(_), None) => true,
            (_, None) => PoseSlot::second_step().contains(&slot),
            (_, Some(_)) => PoseSlot::third_step().contains(&slot),
        }
    }

    /// The kept poses drawn from an older first pose that no new picture
    /// waits beside.
    pub fn outdated_poses(&self) -> Vec<PoseSlot> {
        if !self.grows() {
            return Vec::new();
        }
        self.poses
            .iter()
            .filter(|card| card.place.waiting.is_none())
            .filter(|card| {
                let kept = card.place.kept.as_ref();
                kept.is_some_and(|view| view.marks.contains(&PoseMark::OlderFirstPose))
            })
            .map(|card| PoseSlot::pose(card.key))
            .filter(|slot| !self.is_drawing(*slot))
            .collect()
    }

    /// The poses with something to keep, the longest waiting first. A
    /// linked copy settles nothing.
    pub fn waiting_poses(&self) -> Vec<PoseKey> {
        if self.linked {
            return Vec::new();
        }
        let since = |card: &PoseCard| card.to_keep().map(|(_, view)| view.picture.at).min();
        let mut waiting: Vec<_> = (self.poses.iter())
            .filter_map(|card| Some((since(card)?, card.key)))
            .collect();
        waiting.sort_by_key(|(since, _)| *since);
        waiting.into_iter().map(|(_, key)| key).collect()
    }

    /// The waiting pictures that may be kept in one click: they carry no
    /// mark and take nothing's place.
    pub fn plainly_kept(&self) -> Vec<PosePictureId> {
        if self.linked {
            return Vec::new();
        }
        self.poses
            .iter()
            .flat_map(|card| {
                std::iter::once(&card.place).chain(card.mouths.iter().map(|(_, place)| place))
            })
            .filter(|place| place.kept.is_none())
            .filter_map(|place| place.waiting.as_ref())
            .filter(|view| view.marks.is_empty())
            .map(|view| view.picture.id)
            .collect()
    }
}

/// A step of the mouth on screen: a twelfth of a second.
pub const TALK_STEP: std::time::Duration = std::time::Duration::from_millis(83);

/// The shapes a mouth goes through while the section shows it speak: no
/// words of any language, two short phrases and the breaths after them.
pub const TALK: [Option<Mouth>; 24] = {
    const C: Option<Mouth> = None;
    const S: Option<Mouth> = Some(Mouth::Small);
    const W: Option<Mouth> = Some(Mouth::Wide);
    const R: Option<Mouth> = Some(Mouth::Round);
    [
        S, W, W, S, C, S, R, S, C, S, W, S, C, C, C, S, S, C, W, W, S, C, C, C,
    ]
};

/// A kept pose and the mouths laid over it, to be drawn off the UI
/// thread.
pub struct PoseTalk {
    files: Arc<dyn WorldFiles>,
    folder: PathBuf,
    pose: String,
    mouths: Vec<(Mouth, String, MouthPatch)>,
}

/// The pose with each mouth it has, ready to show.
#[derive(Debug, Clone)]
pub struct PoseFaces {
    pub closed: PoseFrame,
    pub mouths: Vec<(Mouth, PoseFrame)>,
}

impl PoseTalk {
    /// Draws the pose with each of its mouths, `height` pixels tall.
    pub fn faces(&self, height: u32) -> Result<PoseFaces, String> {
        let read = |file: &str| {
            self.files
                .read(&self.folder, file)
                .map_err(|error| error.to_string())
        };
        let edits = self
            .mouths
            .iter()
            .map(|(_, file, patch)| Ok((read(file)?, *patch)))
            .collect::<Result<Vec<_>, String>>()?;
        let mut frames = pose::with_mouths(&read(&self.pose)?, &edits, height)
            .map_err(|error| error.to_string())?
            .into_iter();
        let closed = frames.next().ok_or("no picture")?;
        let shapes = self.mouths.iter().map(|(mouth, ..)| *mouth);
        Ok(PoseFaces {
            closed,
            mouths: shapes.zip(frames).collect(),
        })
    }
}

/// The shape of `has` that shows for `asked`: a shape the pose lacks shows
/// the nearest it has, and the closed mouth in the end.
pub fn nearest_mouth(asked: Option<Mouth>, has: impl Fn(Mouth) -> bool) -> Option<Mouth> {
    let asked = asked?;
    [asked, Mouth::Small].into_iter().find(|mouth| has(*mouth))
}

impl PoseDrawError {
    /// Why it was not done. A name the user's own text holds is said by
    /// [`Bardo::pose_error_text`].
    pub fn message(&self) -> Text {
        match self {
            PoseDrawError::World(WorldError::Busy) => Text::PoseBusy,
            PoseDrawError::World(WorldError::InUse(_)) => Text::PoseInScene,
            PoseDrawError::World(WorldError::OverBudget(_)) => Text::PoseOverBudget,
            PoseDrawError::World(error) => error.message(),
            PoseDrawError::Sheet(PoseSheetError::NoFirstPose) => Text::PoseNoFirst,
            PoseDrawError::Sheet(PoseSheetError::PoseNotKept(_)) => Text::PoseNotKept,
            PoseDrawError::Sheet(PoseSheetError::UnknownPose(_)) => Text::PoseUnknown,
            PoseDrawError::Sheet(PoseSheetError::TooManyPoses) => Text::PoseTooMany,
            PoseDrawError::Sheet(PoseSheetError::FirstPose) => Text::PoseFirstStays,
            PoseDrawError::Sheet(PoseSheetError::Own(error)) => match error {
                OwnPoseError::NameRequired => Text::PoseOwnNameRequired,
                OwnPoseError::NameTooLong => Text::PoseOwnNameTooLong,
                OwnPoseError::GestureRequired => Text::PoseOwnGestureRequired,
                OwnPoseError::GestureTooLong => Text::PoseOwnGestureTooLong,
                OwnPoseError::HoldsName(_) => Text::PoseOwnHoldsName,
            },
            PoseDrawError::NotACharacter => Text::PoseNotACharacter,
            PoseDrawError::FirstPoseAlone => Text::PoseFirstAlone,
            PoseDrawError::NothingToDraw => Text::PoseNothingToDraw,
            PoseDrawError::ModelNotOffered(_) => Text::PoseModelRetired,
            PoseDrawError::NoModel => Text::PoseNoModel,
        }
    }
}

impl Bardo {
    /// [`PoseDrawError::message`] with what it names, in the interface
    /// language.
    pub fn pose_error_text(&self, error: &PoseDrawError) -> String {
        let text = error.message();
        match error {
            PoseDrawError::World(WorldError::InUse(videos)) => {
                self.text_with(text, &[("videos", &videos.join(", "))])
            }
            PoseDrawError::Sheet(PoseSheetError::Own(OwnPoseError::HoldsName(name))) => {
                self.text_with(text, &[("name", name)])
            }
            PoseDrawError::ModelNotOffered(model) => {
                self.text_with(text, &[("model", &self.picture_model_name(model))])
            }
            PoseDrawError::Sheet(PoseSheetError::TooManyPoses) => {
                self.text_with(text, &[("n", &MAX_POSES.to_string())])
            }
            _ => self.text(text).into_owned(),
        }
    }

    /// How people call a picture model: the catalog's name for it, or its
    /// own id once its provider retired it.
    pub fn picture_model_name(&self, model: &ImageModelRef) -> String {
        self.picture_options()
            .iter()
            .find(|option| option.model.id == *model)
            .map_or_else(
                || model.model().to_owned(),
                |option| option.model.name.to_string(),
            )
    }

    /// What a pose is called on screen: the user's own name for theirs.
    pub fn pose_name(&self, sheet: Option<&PoseSheet>, key: PoseKey) -> String {
        match sheet.and_then(|sheet| sheet.own_pose(key)) {
            Some(own) => own.name().to_owned(),
            None => self.text(Text::PoseName(key)).into_owned(),
        }
    }

    /// The line that counts the poses waiting; `None` when none does.
    pub fn poses_waiting_line(&self, waiting: usize) -> Option<String> {
        match waiting {
            0 => None,
            1 => Some(self.text(Text::PoseWaitingOne).into_owned()),
            many => Some(self.text_with(Text::PoseWaitingMany, &[("count", &many.to_string())])),
        }
    }

    /// The looks `character` has a sheet in, each with how many pictures
    /// are in use, the oldest sheet first.
    pub fn pose_looks(&self, character: WorldItemId) -> Result<Vec<(Look, usize)>, WorldError> {
        Ok(self
            .pose_sheets(character)?
            .into_iter()
            .map(|sheet| {
                let kept = sheet.pictures.iter().filter(|picture| picture.is_kept());
                (sheet.look.clone(), kept.count())
            })
            .collect())
    }

    /// The section on `character` in `look`, with the model the user
    /// `picked` for the first pose, if any.
    pub fn pose_screen(
        &self,
        character: WorldItemId,
        look: &Look,
        picked: Option<&ImageModelRef>,
    ) -> Result<PoseScreen, WorldError> {
        let item = self.own_item(character)?;
        let sheet = self
            .pose_sheets(character)?
            .into_iter()
            .find(|sheet| sheet.look == *look);
        let retired = sheet
            .as_ref()
            .and_then(PoseSheet::model)
            .filter(|model| !self.pictures.draws_figures(model));
        let linked = self.is_linked_copy(bardo_domain::LibraryItem::World(character));
        let (model, models) = match (&retired, sheet.as_ref().and_then(PoseSheet::model)) {
            (None, Some(own)) => (Some(own), Vec::new()),
            _ => {
                let models = self.pictures.figure_models();
                let picked = picked.filter(|picked| models.iter().any(|m| m.id == **picked));
                let model = picked
                    .cloned()
                    .or_else(|| self.first_pose_model(sheet.as_ref()));
                let choice = !linked && models.len() > 1;
                (model, if choice { models } else { Vec::new() })
            }
        };
        let missing_key = model
            .as_ref()
            .map(ImageModelRef::provider)
            .filter(|provider| {
                self.key_state_for(item.owner_project, *provider) == KeyState::NotSet
            });
        let chosen_model = self
            .pictures
            .in_force_for_channel(look.channel())
            .ok()
            .filter(|chosen| model.is_some() && !self.pictures.draws_figures(chosen));
        let (work, stopped) = self.pose_work(character, sheet.as_ref());
        let drawn_with = |model: ImageModelRef| PoseDrawnWith {
            not_compared: (self.pictures.figure_models().iter())
                .any(|m| m.id == model && m.figures == Some(Figures::NotCompared)),
            model,
        };
        let settled = sheet.as_ref().and_then(PoseSheet::model);
        let waiting = (sheet.as_ref())
            .and_then(|sheet| sheet.waiting(PoseSlot::FIRST)?.drawing())
            .and_then(|drawn| ImageModelRef::new(drawn.provider, &drawn.model).ok())
            .filter(|waiting| settled.as_ref() != Some(waiting));
        Ok(PoseScreen {
            poses: sheet
                .as_ref()
                .map(|sheet| self.pose_cards(&item, sheet))
                .unwrap_or_default(),
            linked,
            work,
            stopped,
            older_description: sheet
                .as_ref()
                .is_some_and(|sheet| sheet.older_description(item.details.appearance())),
            photographic: matches!(look, Look::Style(style) if style.is_photographic()),
            missing_key,
            model,
            models,
            chosen_model,
            retired,
            drawn_with: settled.map(drawn_with),
            waiting_with: waiting.map(drawn_with),
            sheet,
        })
    }

    fn pose_cards(&self, item: &WorldItem, sheet: &PoseSheet) -> Vec<PoseCard> {
        let view = |picture: &PosePicture| PoseView {
            path: self.pose_picture_path(item, picture),
            marks: marks(sheet, picture),
            picture: picture.clone(),
        };
        let place = |slot: PoseSlot| PosePlace {
            kept: sheet.kept(slot).map(view),
            waiting: sheet.waiting(slot).map(view),
            missing: sheet
                .pictures
                .iter()
                .find(|picture| picture.slot == slot && picture.is_missing())
                .map(view),
        };
        sheet
            .poses()
            .into_iter()
            .map(|key| PoseCard {
                key,
                own: sheet.own_pose(key).cloned(),
                place: place(PoseSlot::pose(key)),
                mouths: Mouth::ALL
                    .into_iter()
                    .map(|mouth| (mouth, place(PoseSlot::mouth(key, mouth))))
                    .filter(|(_, place)| !place.is_empty())
                    .collect(),
            })
            .collect()
    }

    /// The job at work on the character's sheets; or, when none is, the
    /// last one of `sheet` if it ended with a picture left to draw.
    fn pose_work(
        &self,
        character: WorldItemId,
        sheet: Option<&PoseSheet>,
    ) -> (Option<PoseWork>, Option<Job>) {
        let work = Work::PoseSheet(character.to_string());
        let jobs: Vec<Job> = self
            .jobs()
            .into_iter()
            .filter(|job| Work::of(job).as_ref() == Some(&work))
            .collect();
        let of_sheet = |job: &Job| {
            let (of, _) = self.pose_job_asks(job)?;
            sheet.is_some_and(|sheet| sheet.id == of).then_some(())
        };
        if let Some(job) = jobs.iter().find(|job| self.at_work(job)) {
            let total = self.pose_job_asks(job).map_or(0, |(_, asked)| asked);
            return (
                Some(PoseWork {
                    job: job.id(),
                    stopping: !job.state().is_active(),
                    here: of_sheet(job).is_some(),
                    left: self.pose_slots_left(job),
                    total,
                }),
                None,
            );
        }
        let last = jobs.into_iter().rfind(|job| of_sheet(job).is_some());
        let stopped = last.filter(|job| {
            matches!(job.state(), JobState::Failed | JobState::Cancelled)
                && !self.pose_slots_left(job).is_empty()
        });
        (None, stopped)
    }

    /// Keeps each of `pictures`, all waiting in `sheet`.
    pub fn keep_poses(
        &self,
        character: WorldItemId,
        sheet: PoseSheetId,
        pictures: &[PosePictureId],
    ) -> Result<(), PoseDrawError> {
        for picture in pictures {
            self.keep_pose(character, sheet, *picture)?;
        }
        Ok(())
    }

    /// The kept pose `key` of `sheet` with its mouths, what the section
    /// shows speak: with `new`, each as it waits before as it is kept, and
    /// the other way round without. `None` for a pose that was not kept.
    pub fn pose_talk(
        &self,
        character: WorldItemId,
        sheet: &PoseSheet,
        key: PoseKey,
        new: bool,
    ) -> Option<PoseTalk> {
        let character = self.own_item(character).ok()?;
        let pose = sheet.kept(PoseSlot::pose(key))?.drawing()?;
        let mouths = Mouth::ALL
            .into_iter()
            .filter_map(|mouth| {
                let slot = PoseSlot::mouth(key, mouth);
                let (waiting, kept) = (sheet.waiting(slot), sheet.kept(slot));
                let shown = match new {
                    true => waiting.or(kept),
                    false => kept.or(waiting),
                };
                let drawing = shown?.drawing()?;
                Some((mouth, drawing.file.clone(), drawing.mouth?.patch?))
            })
            .collect();
        Some(PoseTalk {
            files: Arc::clone(&self.world_book.files),
            folder: self.world_book.folder(character.owner_project),
            pose: pose.file.clone(),
            mouths,
        })
    }

    /// The picture `id` of `sheet` alone, to be drawn as [`PoseTalk`]
    /// draws; `None` for one refused or lost.
    pub fn pose_still(
        &self,
        character: WorldItemId,
        sheet: &PoseSheet,
        id: PosePictureId,
    ) -> Option<PoseTalk> {
        let character = self.own_item(character).ok()?;
        Some(PoseTalk {
            files: Arc::clone(&self.world_book.files),
            folder: self.world_book.folder(character.owner_project),
            pose: sheet.picture(id)?.drawing()?.file.clone(),
            mouths: Vec::new(),
        })
    }

    /// What a pose sheet's job is called in the list of jobs: the step it
    /// draws.
    pub(crate) fn pose_job_name(&self, job: &Job) -> Option<Text> {
        let slots = crate::pose_sheets::asked_slots(job)?;
        Some(match &slots[..] {
            [PoseSlot::FIRST] => Text::PoseJobFirst,
            slots if slots.iter().all(|slot| slot.mouth.is_some()) => Text::PoseJobMouths,
            _ => Text::PoseJobPoses,
        })
    }
}

fn marks(sheet: &PoseSheet, picture: &PosePicture) -> Vec<PoseMark> {
    let doubtful = picture
        .drawing()
        .and_then(|drawing| drawing.mouth)
        .is_some_and(|mouth| mouth.doubtful);
    [
        (sheet.not_the_same_size(picture), PoseMark::OtherSize),
        (sheet.older_first_pose(picture), PoseMark::OlderFirstPose),
        (doubtful, PoseMark::DoubtfulMouth),
    ]
    .into_iter()
    .filter_map(|(marked, mark)| marked.then_some(mark))
    .collect()
}

#[cfg(test)]
#[path = "pose_screen_tests.rs"]
mod tests;
