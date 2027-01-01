//! A world character's pose sheets (issue #823, ADR-0072): the job that
//! draws them, and what the World screen asks of them.
//!
//! **Three steps, each a click.** The first pose alone; the other poses,
//! drawn from it; the mouths, each an edit of its pose. A picture is drawn
//! only from one the user kept, so no step starts without the one before
//! and none starts by itself: a sheet's job is only ever queued by
//! [`Bardo::draw_poses`].
//!
//! **No picture is paid for twice.** The job keeps each picture, with its
//! outcome, before it asks for the next; run again, it leaves out what is
//! there, whoever drew it. One refused, or whose answer was lost, is kept
//! as such and the job goes on with the others; the user asks for it again
//! from the sheet. A call cut short by a close ends the job as any other
//! paid one (ADR-0030), and starting the step again draws only what is
//! missing.
//!
//! **One model a sheet.** Later pictures are drawn with the first pose's
//! own model, never with the one its provider names in its place.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use bardo_domain::{
    CostPurpose, FigureRequest, GeneratedImage, ImageFormat, ImageModelRef, Job, JobFailure,
    JobFailureKind, JobId, JobKind, LibraryItem, Look, Mouth, MouthFound, PoseDrawing, PoseKey,
    PosePicture, PosePictureId, PoseSheet, PoseSheetError, PoseSheetId, PoseSlot, PoseState,
    ProfileId, Progress, ProviderFailureKind, ReferenceImage, RepositoryError, SecretStore,
    ShownPart, WorldItem, WorldItemId, WorldKind,
};
use bardo_media::pose;
use serde::{Deserialize, Serialize};

use crate::costs::{CostBook, PaidCall, PlannedCall};
use crate::jobs::{JobContext, JobHandler, Work};
use crate::pictures::{Pen, PictureChoice};
use crate::scenes::{id, parse, saved_format, to_json, unexpected};
use crate::world::{WorldBook, WorldError};
use crate::{Bardo, BudgetConsent, SpendEstimate};

/// The job's payload: the sheet, and each picture asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SheetPayload {
    character: String,
    /// The project the character belongs to, which the job is for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    owner_project: Option<String>,
    sheet: String,
    items: Vec<Asked>,
}

/// A picture asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Asked {
    pose: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mouth: Option<String>,
    /// The kept picture it is drawn from; none for a first pose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    from: Option<String>,
    /// The pictures that were in its place when it was asked for: any
    /// other that is there was drawn since.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    had: Vec<String>,
}

impl Asked {
    fn new(sheet: &PoseSheet, slot: PoseSlot) -> Result<Self, PoseSheetError> {
        Ok(Self {
            pose: slot.pose.code().to_string(),
            mouth: slot.mouth.map(|mouth| mouth.code().to_owned()),
            from: sheet.source(slot)?.map(|from| from.id.to_string()),
            had: [sheet.kept(slot), sheet.waiting(slot)]
                .into_iter()
                .flatten()
                .map(|picture| picture.id.to_string())
                .collect(),
        })
    }

    fn slot(&self) -> Option<PoseSlot> {
        Some(PoseSlot {
            pose: PoseKey::from_code(&self.pose)?,
            mouth: match &self.mouth {
                Some(code) => Some(Mouth::from_code(code)?),
                None => None,
            },
        })
    }

    /// Whether it needs no more asking: `job` drew it or was told no, or
    /// another drew it meanwhile.
    fn is_settled(&self, sheet: &PoseSheet, job: JobId) -> bool {
        sheet
            .pictures
            .iter()
            .filter(|picture| Some(picture.slot) == self.slot())
            .any(|picture| {
                picture.job == Some(job)
                    || (picture.drawing().is_some() && !self.had.contains(&picture.id.to_string()))
            })
    }

    /// The picture it is drawn from, while that is still the one kept.
    fn source<'a>(&self, sheet: &'a PoseSheet) -> Result<Option<&'a PosePicture>, ()> {
        let slot = self.slot().ok_or(())?;
        let source = sheet.source(slot).map_err(|_| ())?;
        (source.map(|from| from.id.to_string()) == self.from)
            .then_some(source)
            .ok_or(())
    }
}

/// Whether a kept first pose has settled `sheet` on another model than
/// `model`, one that is still offered: a picture on `model` would show
/// another face.
fn settled_otherwise(sheet: &PoseSheet, model: &ImageModelRef, pictures: &PictureChoice) -> bool {
    sheet
        .model()
        .is_some_and(|own| own != *model && pictures.draws_figures(&own))
}

/// The places the sheet job `job` was asked to draw; `None` for a job of
/// another kind.
pub(crate) fn asked_slots(job: &Job) -> Option<Vec<PoseSlot>> {
    if job.kind() != JobKind::PoseSheet {
        return None;
    }
    let payload: SheetPayload = parse(job.payload()).ok()?;
    Some(payload.items.iter().filter_map(Asked::slot).collect())
}

/// `calls` pictures of a pose sheet drawn with `model`.
fn sheet_call(model: &ImageModelRef, calls: usize) -> PlannedCall {
    crate::pictures::picture_call(model, CostPurpose::PoseSheet, calls as u64)
}

/// What a picture that came was asked with.
struct Came<'a> {
    slot: PoseSlot,
    prompt: String,
    source: Option<&'a PosePicture>,
    /// What went with it: the pose, or the portrait.
    from: Option<ReferenceImage>,
}

/// Draws the pictures of a pose sheet (`JobKind::PoseSheet`); each waits
/// for the user's review.
pub(crate) struct PoseSheetHandler {
    pub(crate) owner: ProfileId,
    pub(crate) book: WorldBook,
    pub(crate) pictures: PictureChoice,
    pub(crate) secrets: Arc<dyn SecretStore>,
    pub(crate) costs: CostBook,
}

impl JobHandler for PoseSheetHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let model = crate::pictures::pinned(payload)
            .ok_or_else(|| unexpected("the job does not say which model draws"))?;
        let payload: SheetPayload = parse(payload)?;
        let character: WorldItemId = id(&payload.character)?;
        let sheet: PoseSheetId = id(&payload.sheet)?;
        // The places in `items` that need no more asking. The sheet says so
        // too, until the user removes a picture there.
        let mut settled: Vec<usize> = match cx.checkpoint() {
            Some(saved) => parse(saved)?,
            None => Vec::new(),
        };
        let total = payload.items.len();
        for (at, asked) in payload.items.iter().enumerate() {
            if settled.contains(&at) {
                continue;
            }
            // Read again for each: both may change between two pictures.
            let Some((item, sheet)) = self.read(character, sheet)? else {
                // Deleted meanwhile: nothing to draw for.
                return Ok(());
            };
            if !asked.is_settled(&sheet, cx.id()) {
                if cx.should_stop() {
                    return Ok(());
                }
                self.draw(asked, &item, &sheet, &model, cx.id())?;
            }
            settled.push(at);
            cx.save_checkpoint(
                to_json(&settled),
                Progress::of(settled.len() as u64, total as u64),
            )
            .map_err(unexpected)?;
        }
        Ok(())
    }
}

impl PoseSheetHandler {
    fn read(
        &self,
        character: WorldItemId,
        sheet: PoseSheetId,
    ) -> Result<Option<(WorldItem, PoseSheet)>, JobFailure> {
        let item = self.book.world.character(character).map_err(unexpected)?;
        let sheet = self.book.pose_sheet(character, sheet).map_err(unexpected)?;
        Ok(item.zip(sheet))
    }

    /// Asks for one picture and keeps what came of it in the sheet: the
    /// picture, a refusal or a lost answer. `Err` when nothing did, which
    /// would stop the others too.
    fn draw(
        &self,
        asked: &Asked,
        item: &WorldItem,
        sheet: &PoseSheet,
        model: &ImageModelRef,
        job: JobId,
    ) -> Result<(), JobFailure> {
        let slot = asked
            .slot()
            .ok_or_else(|| unexpected(format!("unknown pose {}", asked.pose)))?;
        let source = asked.source(sheet).map_err(|()| {
            unexpected(format!(
                "what the pose {} is drawn from was replaced",
                slot.pose
            ))
        })?;
        // A job that failed, run again after another first pose was kept.
        if settled_otherwise(sheet, model, &self.pictures) {
            return Err(unexpected(format!(
                "the sheet is drawn with another model than {}",
                model.model()
            )));
        }
        let folder = self.book.folder(item.owner_project);
        let files = |detail: String| JobFailure::new(JobFailureKind::Files, detail);
        if !self.book.reachable(&folder) {
            return Err(files(format!(
                "the world folder {} cannot be reached",
                folder.display()
            )));
        }
        // What it is drawn from: its pose, or the character's portrait for
        // a first pose, which is drawn without one when there is none.
        let from = match source.and_then(PosePicture::drawing) {
            Some(drawing) => Some(ReferenceImage {
                bytes: self
                    .book
                    .files
                    .read(&folder, &drawing.file)
                    .map_err(|error| {
                        files(format!("the pose it is drawn from will not read: {error}"))
                    })?,
                format: ImageFormat::Png,
            }),
            None => self.portrait(item, sheet)?,
        };
        let prompt = sheet
            .prompt(
                slot,
                item.details.appearance(),
                source.is_none() && from.is_some(),
            )
            .ok_or_else(|| unexpected(format!("the sheet has no pose {}", slot.pose)))?;
        let pen = self.pen(model)?;
        let call = sheet_call(&pen.model, 1);
        // Held until what came of the call is kept: a close before that
        // must not leave the picture to be asked for again by itself.
        let _paying = self.costs.paying(job, &call, None, None)?;
        let drawn = self.pictures.draw_figure(
            &pen,
            FigureRequest {
                model: pen.model.model().to_owned(),
                prompt: prompt.clone(),
                references: from.clone().into_iter().collect(),
            },
        );
        let image = match drawn {
            Ok(image) => image,
            Err(failure) => {
                let detail = format!("{}: {}", pen.name(), failure.detail);
                let state = match failure.kind {
                    // Paid for, and no picture in it.
                    _ if failure.billed.is_some() => PoseState::Lost(detail),
                    ProviderFailureKind::AnswerLost => PoseState::Lost(detail),
                    ProviderFailureKind::Declined => PoseState::Refused(detail),
                    kind => return Err(JobFailure::new(kind.into(), detail)),
                };
                let kept = self.keep_outcome(sheet, slot, state, job);
                self.costs
                    .record_failed(&failure, &call, Some(job), None, None);
                return kept;
            }
        };
        let came = Came {
            slot,
            prompt,
            source,
            from,
        };
        let kept = self.keep_drawn(item, sheet, &pen, &image, came, job);
        // Once the picture is kept, whether it was or not: a crash before
        // this leaves the call's note, which records it once.
        self.costs.record_for_owner(
            PaidCall {
                provider: pen.provider(),
                model: &image.model,
                purpose: CostPurpose::PoseSheet,
                usage: image.usage,
                job: Some(job),
                reported: None,
            },
            item.owner_project,
        );
        kept
    }

    /// Keeps a picture that came, measured, with its file; one that is no
    /// figure is kept as lost.
    fn keep_drawn(
        &self,
        item: &WorldItem,
        sheet: &PoseSheet,
        pen: &Pen,
        image: &GeneratedImage,
        Came {
            slot,
            prompt,
            source,
            from,
        }: Came<'_>,
        job: JobId,
    ) -> Result<(), JobFailure> {
        let folder = self.book.folder(item.owner_project);
        let files = |detail: String| JobFailure::new(JobFailureKind::Files, detail);
        let measure = match pose::measure(&image.bytes) {
            Ok(measure) => measure,
            Err(error) => {
                let detail = format!("{}: {error}", pen.name());
                return self.keep_outcome(sheet, slot, PoseState::Lost(detail), job);
            }
        };
        let mouth = slot.mouth.and(from.as_ref()).map(|pose| {
            pose::find_mouth(&pose.bytes, &image.bytes).unwrap_or(MouthFound {
                patch: None,
                doubtful: true,
            })
        });
        let id = PosePictureId::new();
        let drawing = PoseDrawing {
            file: format!("pose-{id}.{}", image.format.extension()),
            provider: pen.provider(),
            model: pen.model.model().to_owned(),
            prompt,
            from: source.map(|from| from.number),
            measure,
            mouth,
        };
        let file = drawing.file.clone();
        if let Err(error) = self.write(item, &file, &image.bytes) {
            // It was paid for: the sheet says so, and the job, whose next
            // picture would meet the same folder, stops.
            self.keep_outcome(sheet, slot, PoseState::Lost(error.to_string()), job)?;
            return Err(files(error.to_string()));
        }
        let saved = self.keep(
            sheet,
            PosePicture {
                id,
                number: sheet.next_number(),
                slot,
                state: PoseState::Waiting(drawing),
                at: SystemTime::now(),
                job: Some(job),
            },
        );
        // Where the item is now: made global while it was drawn, its files
        // moved before this one was among them.
        let now = self.book.world.character(item.id).map_err(unexpected)?;
        match (&saved, now) {
            (Ok(()), Some(now)) if now.owner_project != item.owner_project => {
                self.write(&now, &file, &image.bytes)
                    .map_err(|error| files(error.to_string()))?;
                let _ = self.book.files.remove(&folder, &file);
            }
            (Ok(()), Some(_)) => {}
            // Nothing points to it.
            _ => {
                let _ = self.book.files.remove(&folder, &file);
            }
        }
        saved
    }

    fn write(&self, item: &WorldItem, file: &str, bytes: &[u8]) -> std::io::Result<()> {
        let folder = self.book.folder(item.owner_project);
        self.book.files.write(&folder, file, bytes)
    }

    /// The character's kept portrait in the sheet's look, as it reads now.
    fn portrait(
        &self,
        item: &WorldItem,
        sheet: &PoseSheet,
    ) -> Result<Option<ReferenceImage>, JobFailure> {
        let Some(portrait) = self.book.usable(item, &sheet.look).map_err(unexpected)? else {
            return Ok(None);
        };
        let folder = self.book.folder(item.owner_project);
        Ok(saved_format(&portrait.file).and_then(|format| {
            let bytes = self.book.files.read(&folder, &portrait.file).ok()?;
            Some(ReferenceImage { bytes, format })
        }))
    }

    /// The sheet's model and the key that pays for it.
    fn pen(&self, model: &ImageModelRef) -> Result<Pen, JobFailure> {
        if !self.pictures.draws_figures(model) {
            return Err(JobFailure::new(
                JobFailureKind::NotAllowed,
                format!(
                    "{} is no longer offered for pose sheets: draw a new first pose",
                    model.model()
                ),
            ));
        }
        PictureChoice::pen_with(&*self.secrets, self.owner, model.clone())
    }

    fn keep_outcome(
        &self,
        sheet: &PoseSheet,
        slot: PoseSlot,
        state: PoseState,
        job: JobId,
    ) -> Result<(), JobFailure> {
        self.keep(
            sheet,
            PosePicture {
                id: PosePictureId::new(),
                number: sheet.next_number(),
                slot,
                state,
                at: SystemTime::now(),
                job: Some(job),
            },
        )
    }

    /// Adds `picture` to the sheet, and removes the files of those that
    /// give way to it. A sheet deleted meanwhile keeps nothing.
    fn keep(&self, sheet: &PoseSheet, picture: PosePicture) -> Result<(), JobFailure> {
        // As it is now: the user may have kept or discarded meanwhile.
        let Some((item, sheet)) = self.read(sheet.character, sheet.id)? else {
            return Ok(());
        };
        let picture = PosePicture {
            number: sheet.next_number(),
            ..picture
        };
        let replaced = self
            .book
            .world
            .save_pose_picture(&sheet, &picture)
            .map_err(unexpected)?;
        self.book
            .erase(item.owner_project, replaced.iter().map(String::as_str));
        Ok(())
    }
}

impl WorldBook {
    pub(crate) fn pose_sheet(
        &self,
        character: WorldItemId,
        sheet: PoseSheetId,
    ) -> Result<Option<PoseSheet>, RepositoryError> {
        Ok(self
            .world
            .pose_sheets(character)?
            .into_iter()
            .find(|found| found.id == sheet))
    }

    /// Removes the files of `pictures`, which the item no longer has, and
    /// neither do its linked copies.
    fn remove_pose_files(&self, item: &WorldItem, pictures: &[&PosePicture]) {
        let copies = self
            .sharing
            .linked_copies(LibraryItem::World(item.id))
            .unwrap_or_default()
            .into_iter()
            .filter_map(|copy| match copy {
                LibraryItem::World(copy) => self.world.character(copy).ok().flatten(),
                _ => None,
            });
        let files: Vec<&str> = pictures
            .iter()
            .filter_map(|picture| Some(picture.drawing()?.file.as_str()))
            .collect();
        for owner in copies
            .map(|copy| copy.owner_project)
            .chain([item.owner_project])
            .collect::<Vec<_>>()
        {
            self.erase(owner, files.iter().copied());
        }
    }

    /// Gives `copy`, a duplicate of `from` in the same folder, its sheets
    /// with copies of their kept pictures.
    pub(crate) fn copy_pose_sheets(
        &self,
        from: WorldItemId,
        copy: &WorldItem,
    ) -> Result<(), RepositoryError> {
        let folder = self.folder(copy.owner_project);
        for sheet in self.world.pose_sheets(from)? {
            let pictures: Vec<PosePicture> = sheet
                .pictures
                .iter()
                .filter_map(|picture| {
                    let PoseState::Kept(drawing) = &picture.state else {
                        return None;
                    };
                    let id = PosePictureId::new();
                    let file = format!("pose-{id}.png");
                    let copied = self
                        .files
                        .read(&folder, &drawing.file)
                        .and_then(|bytes| self.files.write(&folder, &file, &bytes));
                    if let Err(error) = copied {
                        tracing::warn!("a pose was not copied: {error}");
                        return None;
                    }
                    Some(PosePicture {
                        id,
                        state: PoseState::Kept(PoseDrawing {
                            file,
                            ..drawing.clone()
                        }),
                        ..picture.clone()
                    })
                })
                .collect();
            if pictures.is_empty() && sheet.own.is_empty() {
                continue;
            }
            self.world.add_pose_sheet(&PoseSheet {
                id: PoseSheetId::new(),
                character: copy.id,
                pictures,
                ..sheet
            })?;
        }
        Ok(())
    }
}

/// Why something of a pose sheet was not done.
#[derive(Debug, thiserror::Error)]
pub enum PoseDrawError {
    /// The character: not found, a linked copy, no key, over budget…
    #[error(transparent)]
    World(#[from] WorldError),
    #[error(transparent)]
    Sheet(#[from] PoseSheetError),
    /// Only a character has poses.
    #[error("not a character")]
    NotACharacter,
    /// The first pose is drawn alone.
    #[error("the first pose is drawn alone")]
    FirstPoseAlone,
    /// Every picture asked for is there already, or none was asked for.
    #[error("nothing to draw")]
    NothingToDraw,
    /// The sheet's model is no longer offered: a new first pose starts
    /// with a current one.
    #[error("{0} is not offered for pose sheets")]
    ModelNotOffered(ImageModelRef),
    /// No model Bardo offers draws poses.
    #[error("no model draws poses")]
    NoModel,
}

impl From<RepositoryError> for PoseDrawError {
    fn from(error: RepositoryError) -> Self {
        Self::World(WorldError::Repository(error))
    }
}

/// What a click on a step would draw.
#[derive(Debug, Clone, PartialEq)]
pub struct PoseStep {
    /// The pictures it asks for.
    pub draws: Vec<PoseSlot>,
    /// Those left out, since they are kept or wait for the user.
    pub there: Vec<PoseSlot>,
    pub model: ImageModelRef,
    pub estimate: SpendEstimate,
}

/// A step worked out, and what its job is queued with.
struct Planned {
    character: WorldItem,
    /// The sheet, and whether it is new.
    sheet: (PoseSheet, bool),
    step: PoseStep,
}

impl Bardo {
    /// The character's pose sheets.
    pub fn pose_sheets(&self, character: WorldItemId) -> Result<Vec<PoseSheet>, WorldError> {
        self.own_item(character)?;
        Ok(self.world_book.world.pose_sheets(character)?)
    }

    /// Where a drawn picture's file is; `None` for one refused or lost.
    pub fn pose_picture_path(
        &self,
        character: &WorldItem,
        picture: &PosePicture,
    ) -> Option<PathBuf> {
        let folder = self.world_book.folder(character.owner_project);
        Some(
            self.world_book
                .files
                .path(&folder, &picture.drawing()?.file),
        )
    }

    /// What asking for `slots` of the character's sheet in `look` would
    /// draw and cost: those not there yet, or with `again` every one, to
    /// wait beside what is kept.
    pub fn pose_step(
        &self,
        character: WorldItemId,
        look: &Look,
        slots: &[PoseSlot],
        again: bool,
    ) -> Result<PoseStep, PoseDrawError> {
        self.pose_step_with(character, look, slots, again, None)
    }

    /// [`Self::pose_step`] with the model the user `picked`, which counts
    /// for a first pose while the sheet takes another model (#828).
    pub fn pose_step_with(
        &self,
        character: WorldItemId,
        look: &Look,
        slots: &[PoseSlot],
        again: bool,
        picked: Option<&ImageModelRef>,
    ) -> Result<PoseStep, PoseDrawError> {
        Ok(self.plan_poses(character, look, slots, again, picked)?.step)
    }

    fn plan_poses(
        &self,
        character: WorldItemId,
        look: &Look,
        slots: &[PoseSlot],
        again: bool,
        picked: Option<&ImageModelRef>,
    ) -> Result<Planned, PoseDrawError> {
        let character = self.item_to_change(character)?;
        if character.kind != WorldKind::Character {
            return Err(PoseDrawError::NotACharacter);
        }
        let mut asked: Vec<PoseSlot> = Vec::new();
        for slot in slots {
            if !asked.contains(slot) {
                asked.push(*slot);
            }
        }
        if asked.contains(&PoseSlot::FIRST) && asked.len() > 1 {
            return Err(PoseDrawError::FirstPoseAlone);
        }
        let sheets = self.world_book.world.pose_sheets(character.id)?;
        let number = sheets.iter().map(|sheet| sheet.number).max().unwrap_or(0) + 1;
        let sheet = match sheets.into_iter().find(|sheet| sheet.look == *look) {
            Some(sheet) => (sheet, false),
            None => {
                let now = SystemTime::now();
                (
                    PoseSheet::new(character.id, number, look.clone(), now),
                    true,
                )
            }
        };
        sheet.0.can_draw(&asked)?;
        let draws = match again {
            true => asked.clone(),
            false => sheet.0.not_there(&asked),
        };
        if draws.is_empty() {
            return Err(PoseDrawError::NothingToDraw);
        }
        let model = self.pose_model(&sheet.0, draws == [PoseSlot::FIRST], picked)?;
        let estimate =
            self.estimate_for(character.owner_project, &[sheet_call(&model, draws.len())])?;
        let there = asked
            .into_iter()
            .filter(|slot| !draws.contains(slot))
            .collect();
        Ok(Planned {
            character,
            sheet,
            step: PoseStep {
                draws,
                there,
                model,
                estimate,
            },
        })
    }

    /// The model `sheet` is drawn with: its own, or for a first pose, when
    /// it has none that is still offered, the one `picked`, else the one
    /// [`Self::first_pose_model`] starts with.
    fn pose_model(
        &self,
        sheet: &PoseSheet,
        first: bool,
        picked: Option<&ImageModelRef>,
    ) -> Result<ImageModelRef, PoseDrawError> {
        match sheet.model() {
            Some(own) if self.pictures.draws_figures(&own) => Ok(own),
            Some(own) if !first => Err(PoseDrawError::ModelNotOffered(own)),
            _ => match picked {
                Some(picked) if self.pictures.draws_figures(picked) => Ok(picked.clone()),
                Some(picked) => Err(PoseDrawError::ModelNotOffered(picked.clone())),
                None => self
                    .first_pose_model(Some(sheet))
                    .ok_or(PoseDrawError::NoModel),
            },
        }
    }

    /// The model a first pose is drawn with unless the user picks another:
    /// the one that drew the first pose waiting, while it is offered, else
    /// the first of [`PictureChoice::figure_models`].
    pub(crate) fn first_pose_model(&self, sheet: Option<&PoseSheet>) -> Option<ImageModelRef> {
        let waiting = sheet
            .and_then(|sheet| sheet.waiting(PoseSlot::FIRST)?.drawing())
            .and_then(|drawn| ImageModelRef::new(drawn.provider, &drawn.model).ok())
            .filter(|model| self.pictures.draws_figures(model));
        waiting.or_else(|| Some(self.pictures.figure_models().first()?.id.clone()))
    }

    /// Starts the job that draws `slots` of the character's sheet in
    /// `look`, as [`Self::pose_step`] says; the sheet is there from the
    /// first click on. Past a budget it needs `consent`.
    pub fn draw_poses(
        &self,
        character: WorldItemId,
        look: &Look,
        slots: &[PoseSlot],
        again: bool,
        consent: BudgetConsent,
    ) -> Result<JobId, PoseDrawError> {
        self.draw_poses_with(character, look, slots, again, None, consent)
    }

    /// [`Self::draw_poses`] with the model the user `picked`, as
    /// [`Self::pose_step_with`] says.
    pub fn draw_poses_with(
        &self,
        character: WorldItemId,
        look: &Look,
        slots: &[PoseSlot],
        again: bool,
        picked: Option<&ImageModelRef>,
        consent: BudgetConsent,
    ) -> Result<JobId, PoseDrawError> {
        // Before anything else is said of it: what is being drawn would
        // read as missing.
        if self.drawing_poses(character) {
            return Err(WorldError::Busy.into());
        }
        let Planned {
            character,
            sheet: (sheet, new),
            step,
        } = self.plan_poses(character, look, slots, again, picked)?;
        let project = character.owner_project;
        let provider = step.model.provider();
        if self.key_state_for(project, provider) == crate::KeyState::NotSet {
            return Err(WorldError::MissingKey(provider).into());
        }
        let folder = self.world_book.folder(project);
        if !self.world_book.reachable(&folder) {
            return Err(WorldError::FolderNotFound.into());
        }
        let calls = [sheet_call(&step.model, step.draws.len())];
        if let Err(estimate) = self.check_budget_for(project, &calls, consent)? {
            return Err(WorldError::OverBudget(estimate).into());
        }
        let items = step
            .draws
            .iter()
            .map(|slot| Asked::new(&sheet, *slot))
            .collect::<Result<Vec<_>, _>>()?;
        if new {
            self.world_book.world.add_pose_sheet(&sheet)?;
        }
        let payload = SheetPayload {
            character: character.id.to_string(),
            owner_project: project.map(|id| id.to_string()),
            sheet: sheet.id.to_string(),
            items,
        };
        let payload = crate::pictures::pin(to_json(&payload), &step.model);
        let queued = self
            .jobs
            .enqueue(Job::new(self.profile.id, JobKind::PoseSheet, payload));
        if queued.is_err() && new {
            let _ = self.world_book.world.remove_pose_sheet(sheet.id);
        }
        Ok(queued?)
    }

    /// Whether a job is at work on the character's sheets.
    pub fn drawing_poses(&self, character: WorldItemId) -> bool {
        self.work_busy(&Work::PoseSheet(character.to_string()))
    }

    /// Whether a job at work draws from one of `pictures`.
    fn draws_from(&self, character: WorldItemId, pictures: &[&PosePicture]) -> bool {
        let work = Work::PoseSheet(character.to_string());
        self.jobs()
            .iter()
            .filter(|job| self.at_work(job) && Work::of(job).as_ref() == Some(&work))
            .filter_map(|job| parse::<SheetPayload>(job.payload()).ok())
            .flat_map(|payload| payload.items)
            .filter_map(|asked| asked.from)
            .any(|from| {
                pictures
                    .iter()
                    .any(|picture| picture.id.to_string() == from)
            })
    }

    /// Whether `picture` is a first pose, and a job at work draws another
    /// one on another model: kept now, it would settle the sheet's model,
    /// and that job's picture would change it again.
    fn draws_first_otherwise(
        &self,
        character: WorldItemId,
        sheet: PoseSheetId,
        picture: &PosePicture,
    ) -> bool {
        let Some(drawing) = picture
            .drawing()
            .filter(|_| picture.slot == PoseSlot::FIRST)
        else {
            return false;
        };
        let work = Work::PoseSheet(character.to_string());
        self.jobs()
            .iter()
            .filter(|job| self.at_work(job) && Work::of(job).as_ref() == Some(&work))
            .filter(|job| self.pose_job_asks(job).is_some_and(|(of, _)| of == sheet))
            .filter(|job| self.pose_slots_left(job).contains(&PoseSlot::FIRST))
            .filter_map(|job| crate::pictures::pinned(job.payload()))
            .any(|model| (model.provider(), model.model()) != (drawing.provider, &drawing.model))
    }

    /// Keeps a waiting picture, in place of the one kept before; the
    /// mouths of an old pose go with it.
    pub fn keep_pose(
        &self,
        character: WorldItemId,
        sheet: PoseSheetId,
        picture: PosePictureId,
    ) -> Result<(), PoseDrawError> {
        let (item, sheet) = self.pose_sheet_to_change(character, sheet)?;
        let dropped = sheet
            .dropped_by_keeping(picture)
            .ok_or(WorldError::NothingWaiting)?;
        if self.draws_from(character, &dropped)
            || sheet
                .picture(picture)
                .is_some_and(|picture| self.draws_first_otherwise(character, sheet.id, picture))
        {
            return Err(WorldError::Busy.into());
        }
        let ids: Vec<PosePictureId> = dropped.iter().map(|picture| picture.id).collect();
        self.world_book.world.keep_pose_picture(picture, &ids)?;
        self.world_book.remove_pose_files(&item, &dropped);
        // Its linked copies got the row in the same write; the file
        // follows now.
        self.world_book.follow_pictures(character);
        self.compose_showing(ShownPart::Sheet(sheet.id));
        Ok(())
    }

    /// Removes one picture that is not a kept pose: one that waits, what
    /// was refused or lost, or a mouth no scene shows. A kept pose goes with its mouths
    /// ([`Self::remove_pose`]).
    pub fn discard_pose(
        &self,
        character: WorldItemId,
        sheet: PoseSheetId,
        picture: PosePictureId,
    ) -> Result<(), PoseDrawError> {
        let (item, sheet) = self.pose_sheet_to_change(character, sheet)?;
        let picture = sheet
            .picture(picture)
            .filter(|picture| !picture.is_kept() || picture.slot.mouth.is_some())
            .ok_or(WorldError::NothingWaiting)?;
        if picture.is_kept()
            && let Some(mouth) = picture.slot.mouth
        {
            self.refuse_shown(ShownPart::Mouth(sheet.id, picture.slot.pose, mouth))?;
        }
        self.world_book.world.remove_pose_pictures(&[picture.id])?;
        self.world_book.remove_pose_files(&item, &[picture]);
        Ok(())
    }

    /// Describes a pose of the user's own in the sheet; it is drawn as any
    /// other.
    pub fn describe_pose(
        &self,
        character: WorldItemId,
        sheet: PoseSheetId,
        name: &str,
        gesture: &str,
    ) -> Result<PoseKey, PoseDrawError> {
        let (_, mut sheet) = self.pose_sheet_to_change(character, sheet)?;
        let key = sheet.describe_pose(name, gesture)?;
        self.world_book.world.save_own_poses(&sheet)?;
        Ok(key)
    }

    /// Refuses to take `part` out of the World while a composed scene of a
    /// video that is not archived shows it, naming the videos.
    fn refuse_shown(&self, part: ShownPart) -> Result<(), WorldError> {
        match self.world_book.shown_in(part)? {
            videos if videos.is_empty() => Ok(()),
            videos => Err(WorldError::InUse(videos)),
        }
    }

    /// Removes a pose with its mouths, and the user's description of it.
    pub fn remove_pose(
        &self,
        character: WorldItemId,
        sheet: PoseSheetId,
        pose: PoseKey,
    ) -> Result<(), PoseDrawError> {
        let (item, mut sheet) = self.pose_sheet_to_change(character, sheet)?;
        if self.drawing_poses(character) {
            return Err(WorldError::Busy.into());
        }
        self.refuse_shown(ShownPart::Pose(sheet.id, pose))?;
        let dropped: Vec<PosePicture> = sheet
            .dropped_by_removing(pose)?
            .into_iter()
            .cloned()
            .collect();
        let ids: Vec<PosePictureId> = dropped.iter().map(|picture| picture.id).collect();
        self.world_book.world.remove_pose_pictures(&ids)?;
        if sheet.own_pose(pose).is_some() {
            sheet.own.retain(|own| own.key() != pose);
            self.world_book.world.save_own_poses(&sheet)?;
        }
        self.world_book
            .remove_pose_files(&item, &dropped.iter().collect::<Vec<_>>());
        Ok(())
    }

    /// Removes a sheet with all its pictures.
    pub fn remove_pose_sheet(
        &self,
        character: WorldItemId,
        sheet: PoseSheetId,
    ) -> Result<(), PoseDrawError> {
        let (item, sheet) = self.pose_sheet_to_change(character, sheet)?;
        if self.drawing_poses(character) {
            return Err(WorldError::Busy.into());
        }
        self.refuse_shown(ShownPart::Sheet(sheet.id))?;
        self.world_book.world.remove_pose_sheet(sheet.id)?;
        self.world_book
            .remove_pose_files(&item, &sheet.pictures.iter().collect::<Vec<_>>());
        Ok(())
    }

    fn pose_sheet_to_change(
        &self,
        character: WorldItemId,
        sheet: PoseSheetId,
    ) -> Result<(WorldItem, PoseSheet), PoseDrawError> {
        let item = self.item_to_change(character)?;
        let sheet = self
            .world_book
            .pose_sheet(character, sheet)?
            .ok_or(WorldError::NotFound)?;
        Ok((item, sheet))
    }

    /// The pictures of the sheet job `job` that a retry would still ask
    /// for, with their sheet when it is still there; `None` for a job of
    /// another kind.
    fn poses_left(&self, job: &Job) -> Option<(Option<PoseSheet>, Vec<Asked>)> {
        if job.kind() != JobKind::PoseSheet {
            return None;
        }
        let payload: SheetPayload = parse(job.payload()).ok()?;
        let settled: Vec<usize> = job
            .checkpoint()
            .and_then(|saved| serde_json::from_str(saved).ok())
            .unwrap_or_default();
        let sheet = self
            .world_book
            .pose_sheet(id(&payload.character).ok()?, id(&payload.sheet).ok()?)
            .ok()?;
        let left = payload
            .items
            .into_iter()
            .enumerate()
            .filter(|(at, asked)| {
                !settled.contains(at)
                    && !sheet
                        .as_ref()
                        .is_some_and(|sheet| asked.is_settled(sheet, job.id()))
            })
            .map(|(_, asked)| asked)
            .collect();
        Some((sheet, left))
    }

    /// The sheet the job `job` draws in, and how many pictures it was asked
    /// for.
    pub(crate) fn pose_job_asks(&self, job: &Job) -> Option<(PoseSheetId, usize)> {
        let payload: SheetPayload = parse(job.payload()).ok()?;
        Some((id(&payload.sheet).ok()?, payload.items.len()))
    }

    /// The places the sheet job `job` has yet to draw.
    pub(crate) fn pose_slots_left(&self, job: &Job) -> Vec<PoseSlot> {
        let (_, left) = self.poses_left(job).unwrap_or_default();
        left.iter().filter_map(Asked::slot).collect()
    }

    /// What a retry of the sheet job `job` would still pay for.
    pub(crate) fn pose_calls_left(&self, job: &Job) -> Option<Vec<PlannedCall>> {
        let (_, left) = self.poses_left(job)?;
        let model = crate::pictures::pinned(job.payload())?;
        (!left.is_empty()).then(|| vec![sheet_call(&model, left.len())])
    }

    /// Whether `job` is a sheet job with a picture left to draw from one
    /// that is no longer kept, or on another model than the sheet's.
    pub(crate) fn poses_moved_on(&self, job: JobId) -> bool {
        let Some(job) = self.jobs().into_iter().find(|found| found.id() == job) else {
            return false;
        };
        let Some((sheet, left)) = self.poses_left(&job) else {
            return false;
        };
        let Some(sheet) = sheet else {
            return !left.is_empty();
        };
        let otherwise = crate::pictures::pinned(job.payload())
            .is_some_and(|model| settled_otherwise(&sheet, &model, &self.pictures));
        left.iter()
            .any(|asked| otherwise || asked.source(&sheet).is_err())
    }
}

#[cfg(test)]
#[path = "pose_sheets_tests.rs"]
mod tests;
