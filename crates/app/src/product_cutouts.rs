//! The product cut out of its photo (#300, ADR-0070): a job on the
//! computer, free, that runs a local model on one of the product's photos
//! and leaves a cutout waiting for the user. Nothing shows it until the
//! user saw it beside the card and kept it.
//!
//! - The model is downloaded on first use from a release of Bardo's own
//!   repository, checked against the SHA-256 this build pins, and kept
//!   with Bardo's data. Photos never leave the computer.
//! - One cut runs at a time, never beside a take's analysis
//!   ([`LocalModels`]), and only with the memory it needs free.
//! - A mask says little about whether a cutout is right, so the guard
//!   (`bardo_domain::CutoutMask::doubts`) only chooses what is suggested.
//!
//! The kept cutout stands in ads where a transparent PNG would; every
//! other use keeps the user's own file.

use std::sync::{Arc, Mutex, RwLock, RwLockReadGuard, RwLockWriteGuard, TryLockError};
use std::time::{Duration, SystemTime};

use bardo_domain::{
    BackdropDirection, BackdropPaint, CardLayout, CardRecipe, CardTextAlign, CutoutModel,
    CutoutState, FrameShape, InstallerStore, Job, JobFailure, JobFailureKind, JobId, JobKind,
    JobState, PendingCutout, ProductCutter, ProductId, ProductImage, ProductImageId, ProductLayout,
    ProductPicture, ProductRepository, ProfileId, Progress, ReleaseFeed, RepositoryError,
    RunnerRole, SHOT_SHORT_SIDE, ShotArea, ShotColor, ShotComposer, ShotError, VideoProjectId,
    WaitingCutout,
};
use serde::{Deserialize, Serialize};

use crate::downloads::{Fetched, Wanted, fetch, sha256_of};
use crate::jobs::{JobContext, JobHandler, Work};
use crate::scenes::{SceneError, id, parse, to_json, unexpected};
use crate::{Bardo, Text};

/// How long a cut waits while another cut or a take's analysis runs.
const CUT_WAIT: Duration = Duration::from_secs(3);

/// The share of a job's progress downloading the model takes, when it has
/// to; the cut itself takes seconds.
pub const CUTOUT_DOWNLOAD_PERMILLE: u64 = 900;

/// What the job's checkpoint says it is doing. Nothing is resumed from
/// it: a cut starts over in seconds, and a download is a new one.
const DOWNLOADING: &str = "downloading";
const CUTTING: &str = "cutting";

/// Keeps a cut and the analyses of takes from running at the same time:
/// each loads models of its own, and together they may not fit in memory.
/// Any number of analyses may run at once, as before.
#[derive(Clone, Default)]
pub(crate) struct LocalModels(Arc<RwLock<()>>);

impl LocalModels {
    /// For an analysis; `None` while a cut runs.
    pub(crate) fn analyze(&self) -> Option<RwLockReadGuard<'_, ()>> {
        match self.0.try_read() {
            Ok(guard) => Some(guard),
            Err(TryLockError::Poisoned(guard)) => Some(guard.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        }
    }

    /// For a cut; `None` while an analysis or another cut runs.
    pub(crate) fn cut(&self) -> Option<RwLockWriteGuard<'_, ()>> {
        match self.0.try_write() {
            Ok(guard) => Some(guard),
            Err(TryLockError::Poisoned(guard)) => Some(guard.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CutoutError {
    #[error("the product or its photo was not found")]
    NotFound,
    /// A linked copy is read-only (#340).
    #[error("a linked copy")]
    Linked,
    /// Only an opaque photo of the user's is cut.
    #[error("the image is no photo to cut")]
    NotOffered,
    #[error("the photo is already being cut")]
    Busy,
    /// A cut needs more memory than is free, both in bytes.
    #[error("{free} bytes of memory are free and a cut needs {needed}")]
    LowMemory { free: u64, needed: u64 },
    /// No cutout waits for a choice, or none is kept.
    #[error("no cutout waits")]
    NothingWaiting,
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl CutoutError {
    /// What the screen says. `LowMemory`'s text takes `{free}` and
    /// `{needed}`: see [`Bardo::cutout_error_text`].
    pub fn message(&self) -> Text {
        match self {
            CutoutError::NotFound => Text::ProductImageNotFound,
            CutoutError::Linked => Text::SharingLinkedReadOnly,
            CutoutError::NotOffered => Text::CutoutNotOffered,
            CutoutError::Busy => Text::CutoutBusy,
            CutoutError::LowMemory { .. } => Text::CutoutLowMemory,
            CutoutError::NothingWaiting => Text::CutoutNothingWaiting,
            CutoutError::Repository(_) => Text::CutoutNotSaved,
        }
    }
}

/// What a cut is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutoutStep {
    /// Not started, or waiting for another local model to finish.
    Waiting,
    /// The model is being downloaded, once.
    Downloading,
    Cutting,
}

/// One of a product's images as its cutout goes.
#[derive(Debug, Clone)]
pub struct CutoutView {
    pub image: ProductImageId,
    /// Whether *Cut out* is offered: an opaque photo of the user's, with
    /// no cutout kept, on a product that is not a linked copy.
    pub offered: bool,
    /// A cutout Bardo made is kept.
    pub kept: bool,
    /// Whether the kept one may be removed (not on a linked copy).
    pub removable: bool,
    /// The cutout waiting for the user's choice.
    pub pending: Option<WaitingCutout>,
    /// The photo's latest cut.
    pub job: Option<Job>,
}

impl CutoutView {
    /// What the cut under way is doing; `None` when none is.
    pub fn step(&self) -> Option<CutoutStep> {
        let job = self.job.as_ref().filter(|job| job.state().is_active())?;
        Some(match (job.state(), job.checkpoint()) {
            (JobState::Running, Some(CUTTING)) => CutoutStep::Cutting,
            (JobState::Running, Some(DOWNLOADING)) => CutoutStep::Downloading,
            _ => CutoutStep::Waiting,
        })
    }
}

/// What a picture made to look at leaves around the product, in the pixels
/// of a composed picture. An ad keeps room for captions and motion; here
/// the product is as large as it gets, so its edges show.
const LOOK_MARGIN: u32 = 48;

/// What the cutout stands on in its large view. The backdrop an ad picks
/// by itself is made to suit the product, so it can hide what was left of
/// the old background; one of these two shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutoutGround {
    Dark,
    Light,
}

impl CutoutGround {
    pub const ALL: [CutoutGround; 2] = [CutoutGround::Dark, CutoutGround::Light];

    fn paint(self) -> BackdropPaint<'static> {
        let color = match self {
            CutoutGround::Dark => ShotColor::BLACK,
            CutoutGround::Light => ShotColor::WHITE,
        };
        BackdropPaint::Plain {
            from: color,
            to: color,
            direction: BackdropDirection::Down,
        }
    }
}

/// The pictures that show a cutout to the user, each a square of the
/// pixels it takes on screen: one scaled by the window itself comes out
/// with jagged edges, and the edges are what there is to judge. Run it off
/// the UI thread: it reads and composes.
#[must_use = "nothing is composed until it runs"]
pub struct CutoutLook {
    composer: Arc<dyn ShotComposer>,
    products: Arc<dyn ProductRepository>,
    product: ProductId,
    image: ProductImageId,
    side: u32,
}

/// The cutout and the card, as PNG files' bytes.
pub struct CutoutPictures {
    pub cutout: Vec<u8>,
    pub card: Vec<u8>,
}

impl CutoutLook {
    /// The waiting cutout and its card, each on the backdrop an ad gives it.
    pub fn both(self) -> Result<CutoutPictures, ShotError> {
        let cutout = self.waiting()?.ok_or_else(gone)?;
        let photo = self.photo()?.picture;
        Ok(CutoutPictures {
            cutout: self.compose(&cutout, ProductLayout::Cutout, BackdropPaint::Auto)?,
            card: self.compose(&photo, ProductLayout::Card, BackdropPaint::Auto)?,
        })
    }

    /// The cutout alone on `ground`, as a PNG file's bytes: the waiting
    /// one, else the one in use.
    pub fn alone(self, ground: CutoutGround) -> Result<Vec<u8>, ShotError> {
        let cutout = match self.waiting()? {
            Some(waiting) => waiting,
            None => self.photo()?.cutout.ok_or_else(gone)?,
        };
        self.compose(&cutout, ProductLayout::Cutout, ground.paint())
    }

    fn photo(&self) -> Result<ProductImage, ShotError> {
        let images = self.products.images(self.product).map_err(unread)?;
        let photo = images.into_iter().find(|found| found.id == self.image);
        photo.ok_or_else(gone)
    }

    fn waiting(&self) -> Result<Option<ProductPicture>, ShotError> {
        let waiting = self.products.pending_cutouts(self.product);
        let waiting = waiting.map_err(unread)?.into_iter();
        Ok(waiting
            .filter(|found| found.image == self.image)
            .map(|found| found.picture)
            .next())
    }

    fn compose(
        &self,
        picture: &ProductPicture,
        layout: ProductLayout,
        backdrop: BackdropPaint<'_>,
    ) -> Result<Vec<u8>, ShotError> {
        // Shadows and corners are made for a composed picture's own size,
        // so it is composed at that and then scaled to the screen's.
        let room = ShotArea {
            x: LOOK_MARGIN,
            y: LOOK_MARGIN,
            width: SHOT_SHORT_SIDE - 2 * LOOK_MARGIN,
            height: SHOT_SHORT_SIDE - 2 * LOOK_MARGIN,
        };
        let recipe = CardRecipe {
            shape: FrameShape::Square,
            layout: CardLayout {
                width: SHOT_SHORT_SIDE,
                height: SHOT_SHORT_SIDE,
                // Nothing is written on it.
                text: room,
                align: CardTextAlign::Middle,
                product: Some(room),
                logo: None,
            },
            backdrop,
            product: Some((picture.bytes(), layout)),
            logo: None,
        };
        let composed = self.composer.compose_card(&recipe)?.png;
        self.composer.scaled_down(&composed, self.side)
    }
}

fn unread(error: RepositoryError) -> ShotError {
    ShotError::Failed(error.to_string())
}

fn gone() -> ShotError {
    ShotError::Failed("the cutout is gone".into())
}

/// The job's payload: the photo it cuts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct CutPayload {
    product: String,
    photo: String,
}

/// Cuts products out of their photos (`JobKind::ProductCutout`).
pub(crate) struct ProductCutoutHandler {
    pub(crate) owner: ProfileId,
    pub(crate) products: Arc<dyn ProductRepository>,
    pub(crate) composer: Arc<dyn ShotComposer>,
    pub(crate) cutter: Arc<dyn ProductCutter>,
    /// Where the model is kept once it is whole and checked.
    pub(crate) models: Arc<dyn InstallerStore>,
    pub(crate) feed: Arc<dyn ReleaseFeed>,
    pub(crate) local_models: LocalModels,
    /// Held while a cut runs, its download included: one at a time.
    pub(crate) slot: Mutex<()>,
}

impl JobHandler for ProductCutoutHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let payload: CutPayload = parse(payload)?;
        let product: ProductId = id(&payload.product)?;
        let image: ProductImageId = id(&payload.photo)?;
        let _slot = match self.slot.try_lock() {
            Ok(slot) => slot,
            Err(TryLockError::Poisoned(slot)) => slot.into_inner(),
            Err(TryLockError::WouldBlock) => {
                cx.defer(SystemTime::now() + CUT_WAIT);
                return Ok(());
            }
        };
        // Before anything is read: while an analysis runs, the memory it
        // uses is not this photo's to judge, and the wait may be long.
        if self.local_models.cut().is_none() {
            cx.defer(SystemTime::now() + CUT_WAIT);
            return Ok(());
        }
        let Some(photo) = self.photo_to_cut(product, image)? else {
            return Ok(());
        };
        // An earlier attempt may have saved the cutout and stopped before
        // the queue recorded the job as done.
        let waiting = self
            .products
            .cutout_states(product)
            .map_err(unexpected)?
            .into_iter()
            .filter(|state| state.image == image)
            .filter_map(|state| state.waiting)
            .any(|cutout| cutout.job == Some(cx.id()));
        if waiting {
            return Ok(());
        }
        let model = self.cutter.model();
        self.enough_memory(&model)?;
        if !self.has_model(&model)? && self.download(&model, cx)? == Fetched::Stopped {
            return Ok(());
        }
        if cx.should_stop() {
            return Ok(());
        }
        let Some(_alone) = self.local_models.cut() else {
            cx.defer(SystemTime::now() + CUT_WAIT);
            return Ok(());
        };
        // What was free may have been taken while the model came in.
        self.enough_memory(&model)?;
        cx.save_checkpoint(CUTTING, Progress::of(CUTOUT_DOWNLOAD_PERMILLE, 1000))
            .map_err(unexpected)?;
        let unreadable =
            |error: ShotError| JobFailure::new(JobFailureKind::Files, error.to_string());
        let seen = self
            .composer
            .cutout_photo(photo.picture.bytes(), model.input)
            .map_err(unreadable)?;
        let mask = self
            .cutter
            .mask(&self.models.path(&model.file), &seen)
            .map_err(unexpected)?;
        if cx.should_stop() {
            return Ok(());
        }
        let Some(bytes) = self
            .composer
            .cut_out(photo.picture.bytes(), &mask)
            .map_err(unreadable)?
        else {
            return Err(JobFailure::new(
                JobFailureKind::NothingToCut,
                "the mask is empty",
            ));
        };
        let picture = ProductPicture::cutout(bytes)
            .map_err(|error| unexpected(format!("the cutout is no cutout: {error:?}")))?;
        // Cancelled, removed or marked as a screen meanwhile: nothing is
        // put up for a choice.
        if cx.should_stop() || self.photo_to_cut(product, image)?.is_none() {
            return Ok(());
        }
        self.products
            .save_pending_cutout(&PendingCutout {
                image,
                product,
                picture,
                doubts: mask.doubts(),
                job: Some(cx.id()),
                made_at: crate::publications::whole_millis(SystemTime::now()),
            })
            .map_err(unexpected)?;
        tracing::info!("cut a product out of its photo, waiting for the user's choice");
        Ok(())
    }
}

impl ProductCutoutHandler {
    /// The photo to cut; `None` when it is gone, or no longer one to cut.
    fn photo_to_cut(
        &self,
        product: ProductId,
        image: ProductImageId,
    ) -> Result<Option<ProductImage>, JobFailure> {
        let owned = self
            .products
            .get(product)
            .map_err(unexpected)?
            .is_some_and(|found| found.owner == self.owner);
        if !owned {
            return Ok(None);
        }
        Ok(self
            .products
            .images(product)
            .map_err(unexpected)?
            .into_iter()
            .find(|found| found.id == image && found.may_be_cut()))
    }

    fn enough_memory(&self, model: &CutoutModel) -> Result<(), JobFailure> {
        let free = self.cutter.free_memory();
        if free < model.memory {
            return Err(JobFailure::new(
                JobFailureKind::LowMemory,
                format!("{free} bytes are free and {} are needed", model.memory),
            ));
        }
        Ok(())
    }

    /// Whether the model is there and is the file this build pins. A file
    /// that is not (damaged, or another version's) is deleted.
    fn has_model(&self, model: &CutoutModel) -> Result<bool, JobFailure> {
        let files =
            |error: std::io::Error| JobFailure::new(JobFailureKind::Files, error.to_string());
        let Some(mut file) = self.models.open(&model.file).map_err(files)? else {
            return Ok(false);
        };
        let digest = sha256_of(&mut file).map_err(files)?;
        drop(file);
        if digest == model.sha256 {
            return Ok(true);
        }
        tracing::warn!("the cutout model kept is not the one this version uses; deleting it");
        self.models.discard(&model.file).map_err(files)?;
        Ok(false)
    }

    fn download(&self, model: &CutoutModel, cx: &mut JobContext) -> Result<Fetched, JobFailure> {
        cx.save_checkpoint(DOWNLOADING, Progress::ZERO)
            .map_err(unexpected)?;
        // What an earlier version used. A partial file may be another
        // window's: those go when Bardo starts ([`Bardo::prune_models`]).
        if let Err(error) = self.models.prune(&|_| false, true) {
            tracing::warn!("could not delete an old cutout model: {error}");
        }
        let wanted = Wanted {
            name: &model.file,
            url: &model.url,
            size: model.size,
            sha256: &model.sha256,
        };
        let size = model.size.max(1);
        let fetched = fetch(&*self.feed, &*self.models, &wanted, cx, &|done| {
            Progress::of(done.min(size) * CUTOUT_DOWNLOAD_PERMILLE, size * 1000)
        })
        .map_err(|failure| match failure.kind {
            // Not tried again by itself: the user is waiting for it, and
            // is told at once.
            JobFailureKind::ProviderUnavailable | JobFailureKind::UnexpectedAnswer => {
                JobFailure::new(JobFailureKind::ModelDownload, failure.detail)
            }
            _ => failure,
        })?;
        if fetched == Fetched::Kept {
            tracing::info!("downloaded and checked the cutout model");
        }
        Ok(fetched)
    }
}

/// The photo a cut's job is of.
fn photo_of(job: &Job) -> Option<ProductImageId> {
    if job.kind() != JobKind::ProductCutout {
        return None;
    }
    let payload: CutPayload = serde_json::from_str(job.payload()).ok()?;
    payload.photo.parse::<uuid::Uuid>().ok().map(Into::into)
}

impl Bardo {
    fn product_is_mine(&self, product: ProductId) -> Result<(), CutoutError> {
        self.products
            .get(product)?
            .filter(|found| found.owner == self.profile.id)
            .map(drop)
            .ok_or(CutoutError::NotFound)
    }

    /// Deletes the partial models a crash left, when Bardo starts: never
    /// while another window or a job of this one may be writing one.
    pub(crate) fn prune_models(&self) {
        let downloading = self
            .jobs()
            .iter()
            .any(|job| job.kind() == JobKind::ProductCutout && job.state().is_active());
        if self.role != RunnerRole::App || crate::backup::another_window() || downloading {
            return;
        }
        if let Err(error) = self.models.prune(&|_| true, false) {
            tracing::warn!("could not delete a partial cutout model: {error}");
        }
    }

    /// The photo, refused on a linked copy: what changes its cutout.
    fn cutout_to_change(
        &self,
        product: ProductId,
        image: ProductImageId,
    ) -> Result<CutoutState, CutoutError> {
        self.product_is_mine(product)?;
        let found = self
            .products
            .cutout_states(product)?
            .into_iter()
            .find(|found| found.image == image)
            .ok_or(CutoutError::NotFound)?;
        if self.is_linked_copy(bardo_domain::LibraryItem::Product(product)) {
            return Err(CutoutError::Linked);
        }
        Ok(found)
    }

    /// How the cutouts of the product's images stand, in their order.
    pub fn product_cutouts(&self, product: ProductId) -> Result<Vec<CutoutView>, CutoutError> {
        self.product_is_mine(product)?;
        let linked = self.is_linked_copy(bardo_domain::LibraryItem::Product(product));
        Ok(self
            .products
            .cutout_states(product)?
            .into_iter()
            .map(|state| CutoutView {
                image: state.image,
                offered: !linked && state.may_be_cut,
                kept: state.kept,
                removable: !linked,
                pending: state.waiting.filter(|_| state.may_be_cut),
                job: self.cutout_job(state.image),
            })
            .collect())
    }

    /// The photo's cut to show: one still under way, else the latest.
    pub fn cutout_job(&self, image: ProductImageId) -> Option<Job> {
        let jobs: Vec<Job> = self
            .jobs()
            .into_iter()
            .filter(|job| photo_of(job) == Some(image))
            .collect();
        let active = jobs.iter().rev().find(|job| job.state().is_active());
        active.or(jobs.last()).cloned()
    }

    /// Whether the cutout model is on this computer. It is checked again
    /// before each cut.
    pub fn has_cutout_model(&self) -> bool {
        self.models.exists(&self.cutter.model().file)
    }

    /// How large the cutout model's download is, as the user reads sizes.
    pub fn cutout_model_size(&self) -> String {
        self.size_text(self.cutter.model().size)
    }

    /// What the screen says of `error`.
    pub fn cutout_error_text(&self, error: &CutoutError) -> String {
        match error {
            CutoutError::LowMemory { free, needed } => self.text_with(
                error.message(),
                &[
                    ("free", &self.size_text(*free)),
                    ("needed", &self.size_text(*needed)),
                ],
            ),
            _ => self.text(error.message()).into(),
        }
    }

    /// Starts a job that cuts the product out of `image`, for free, on
    /// this computer. The cutout waits for the user's choice, in place of
    /// one still waiting. Refused, with nothing started, when too little
    /// memory is free.
    pub fn cut_out_product_photo(
        &self,
        product: ProductId,
        image: ProductImageId,
    ) -> Result<JobId, CutoutError> {
        if !self.cutout_to_change(product, image)?.may_be_cut {
            return Err(CutoutError::NotOffered);
        }
        if self.work_busy(&Work::Cutout(image.to_string())) {
            return Err(CutoutError::Busy);
        }
        // While another local model runs, the cut waits for it, and what is
        // free is looked at once it is done.
        let alone = self.local_models.cut().is_some();
        let (free, needed) = (self.cutter.free_memory(), self.cutter.model().memory);
        if alone && free < needed {
            tracing::info!(
                free,
                needed,
                "too little memory is free to cut a product out"
            );
            return Err(CutoutError::LowMemory { free, needed });
        }
        let payload = CutPayload {
            product: product.to_string(),
            photo: image.to_string(),
        };
        let job = Job::new(self.profile.id, JobKind::ProductCutout, to_json(&payload));
        Ok(self.jobs.enqueue(job)?)
    }

    /// The pictures that show the cutout of `image` to the user, `side`
    /// pixels square and never larger than composed (1080).
    pub fn cutout_look(
        &self,
        product: ProductId,
        image: ProductImageId,
        side: u32,
    ) -> Result<CutoutLook, CutoutError> {
        self.product_is_mine(product)?;
        Ok(CutoutLook {
            composer: Arc::clone(&self.composer),
            products: Arc::clone(&self.products),
            product,
            image,
            side,
        })
    }

    /// Keeps the waiting cutout: from now on the photo stands in ads as a
    /// transparent PNG would. Pictures composed before show as waiting to
    /// be composed again.
    pub fn keep_product_cutout(
        &self,
        product: ProductId,
        image: ProductImageId,
    ) -> Result<(), CutoutError> {
        self.cutout_to_change(product, image)?;
        if !self.products.keep_pending_cutout(product, image)? {
            return Err(CutoutError::NothingWaiting);
        }
        tracing::info!("kept a cutout");
        Ok(())
    }

    /// Drops the waiting cutout: the photo stays a card.
    pub fn discard_product_cutout(
        &self,
        product: ProductId,
        image: ProductImageId,
    ) -> Result<(), CutoutError> {
        self.cutout_to_change(product, image)?;
        if !self.products.remove_pending_cutout(product, image)? {
            return Err(CutoutError::NothingWaiting);
        }
        Ok(())
    }

    /// Removes the kept cutout: the photo is a card again. It can be cut
    /// again at any time.
    pub fn remove_product_cutout(
        &self,
        product: ProductId,
        image: ProductImageId,
    ) -> Result<(), CutoutError> {
        self.cutout_to_change(product, image)?;
        if !self.products.remove_cutout(product, image)? {
            return Err(CutoutError::NothingWaiting);
        }
        tracing::info!("removed a kept cutout");
        Ok(())
    }

    /// Composes again, for free, the scenes of `project` that show `image`
    /// and whose picture no longer matches it: what the user expects right
    /// after choosing in a product shot's inspector. `None` when there is
    /// nothing to compose, or the scenes are busy; what is left then shows
    /// as waiting to be composed.
    pub fn compose_shots_of(
        &self,
        project: VideoProjectId,
        image: ProductImageId,
    ) -> Result<Option<JobId>, SceneError> {
        if self.scenes_idle(project).is_err() || self.clips_running(project) {
            return Ok(None);
        }
        let plan = self.own_plan(project)?;
        let project = self.scenes_project(project)?;
        let aspect = self.video_format(&project)?.aspect();
        let mut shots = self.missing_shots(&project, &plan, aspect)?;
        shots.retain(|&index| {
            plan.scene(index)
                .ok()
                .and_then(|scene| scene.shot())
                .is_some_and(|shot| shot.image == Some(image))
        });
        if shots.is_empty() {
            return Ok(None);
        }
        self.compose_scenes(&plan, &project, shots).map(Some)
    }
}

/// A cutter whose mask is a recorded one, for tests.
#[cfg(test)]
pub(crate) mod testing {
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

    use bardo_domain::{CutError, CutoutMask, CutoutPhoto};
    use sha2::{Digest as _, Sha256};

    use super::*;

    pub(crate) const MODEL: &[u8] = b"a cutout model";
    pub(crate) const MODEL_URL: &str = "https://example.test/cutout.onnx";
    pub(crate) const MODEL_FILE: &str = "cutout.onnx";
    pub(crate) const NEEDED: u64 = 1_400_000_000;

    /// The side of the photo the fake takes, and of its mask.
    pub(crate) const SIDE: usize = 64;

    pub(crate) struct FakeCutter {
        pub(crate) free: AtomicU64,
        pub(crate) masks: AtomicUsize,
        /// Models loaded and not yet let go of.
        pub(crate) loaded: AtomicUsize,
        /// While set, a cut hangs as a long one would.
        pub(crate) hang: AtomicBool,
        pub(crate) mask: Mutex<CutoutMask>,
        /// The last photo it was given.
        pub(crate) seen: Mutex<Option<CutoutPhoto>>,
    }

    /// A mask with the box from `left`, `top` to `right`, `bottom` (of
    /// [`SIDE`]) as the product.
    pub(crate) fn boxed(left: usize, top: usize, right: usize, bottom: usize) -> CutoutMask {
        let alpha = (0..SIDE * SIDE)
            .map(|at| {
                let (x, y) = (at % SIDE, at / SIDE);
                f32::from(x >= left && x < right && y >= top && y < bottom)
            })
            .collect();
        CutoutMask::new(SIDE, SIDE, alpha).unwrap()
    }

    impl Default for FakeCutter {
        fn default() -> Self {
            Self {
                free: AtomicU64::new(8_000_000_000),
                masks: AtomicUsize::new(0),
                loaded: AtomicUsize::new(0),
                hang: AtomicBool::new(false),
                mask: Mutex::new(boxed(16, 16, 48, 48)),
                seen: Mutex::new(None),
            }
        }
    }

    struct Loaded<'a>(&'a AtomicUsize);

    impl Drop for Loaded<'_> {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }

    impl ProductCutter for FakeCutter {
        fn model(&self) -> CutoutModel {
            CutoutModel {
                file: MODEL_FILE.into(),
                url: MODEL_URL.into(),
                sha256: crate::downloads::hex(&Sha256::digest(MODEL)),
                size: MODEL.len() as u64,
                input: (SIDE as u32, SIDE as u32),
                memory: NEEDED,
            }
        }

        fn free_memory(&self) -> u64 {
            self.free.load(Ordering::SeqCst)
        }

        fn mask(&self, _: &Path, photo: &CutoutPhoto) -> Result<CutoutMask, CutError> {
            self.loaded.fetch_add(1, Ordering::SeqCst);
            let _loaded = Loaded(&self.loaded);
            self.masks.fetch_add(1, Ordering::SeqCst);
            while self.hang.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(2));
            }
            *self.seen.lock().unwrap() = Some(photo.clone());
            Ok(self.mask.lock().unwrap().clone())
        }
    }
}

#[cfg(test)]
mod tests;
