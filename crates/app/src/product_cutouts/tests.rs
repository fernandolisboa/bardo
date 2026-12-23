use std::sync::atomic::Ordering;

use bardo_domain::{
    CutoutDoubt, ProductImageKind, ProductLayout, ProjectFiles as _, SceneKind, ShotLook,
    VideoProject,
};
use bardo_storage::MemoryInstallers;

use super::testing::{FakeCutter, MODEL, MODEL_FILE, MODEL_URL, NEEDED, SIDE, boxed};
use super::*;
use crate::ad_scenes::ad_tests::{answer, narrated_ad, plan_with};
use crate::scenes::tests::{Harness, done, wait_done};

const RED: [u8; 3] = [200, 40, 30];
const WALL: [u8; 3] = [90, 120, 200];

/// A 640 × 640 photo: a red product, 320 px a side, in the middle of a
/// blue wall.
fn photo() -> Vec<u8> {
    let picture = image::RgbImage::from_fn(640, 640, |x, y| {
        let inside = (160..480).contains(&x) && (160..480).contains(&y);
        image::Rgb(if inside { RED } else { WALL })
    });
    let mut bytes = Vec::new();
    picture
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
    bytes
}

struct Setup {
    h: Harness,
    models: MemoryInstallers,
}

impl Setup {
    /// Bardo's release holds the model; nothing is on this computer.
    fn new() -> Self {
        let models = MemoryInstallers::default();
        let mut h = Harness::new();
        h.models = Arc::new(models.clone());
        let setup = Self { h, models };
        setup.publish(MODEL);
        setup
    }

    fn publish(&self, bytes: &[u8]) {
        self.h
            .releases
            .files
            .lock()
            .unwrap()
            .insert(MODEL_URL.into(), Ok(bytes.to_vec()));
    }

    fn withdraw(&self) {
        self.h.releases.files.lock().unwrap().clear();
    }

    fn cutter(&self) -> &FakeCutter {
        &self.h.cutter
    }

    fn downloads(&self) -> usize {
        self.h.releases.downloads.load(Ordering::SeqCst)
    }
}

fn add_photo(app: &Bardo, product: ProductId) -> ProductImage {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("photo.png");
    std::fs::write(&path, photo()).unwrap();
    app.import_product_image(product, &path, true).unwrap()
}

/// A product with one photo.
fn with_photo(app: &Bardo) -> (ProductId, ProductImage) {
    let product = crate::ad_angles::testing::product(app).id;
    (product, add_photo(app, product))
}

fn view(app: &Bardo, product: ProductId) -> CutoutView {
    app.product_cutouts(product).unwrap().remove(0)
}

fn until(what: &str, mut holds: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while !holds() {
        assert!(std::time::Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn decoded(bytes: &[u8]) -> image::RgbaImage {
    image::load_from_memory(bytes).unwrap().to_rgba8()
}

#[test]
fn a_cutout_waits_beside_the_card_until_the_user_keeps_it() {
    let s = Setup::new();
    let app = s.h.start();
    let (product, image) = with_photo(&app);
    let before = view(&app, product);
    assert!(before.offered && !before.kept && before.pending.is_none());

    done(&app, app.cut_out_product_photo(product, image.id).unwrap());

    // Seen upright and whole, at the model's size.
    let seen = s.cutter().seen.lock().unwrap().clone().unwrap();
    assert_eq!((seen.width, seen.height), (SIDE, SIDE));
    let waiting = view(&app, product);
    assert_eq!(waiting.step(), None);
    let pending = waiting.pending.expect("a cutout waits");
    assert!(pending.suggested(), "{:?}", pending.doubts);
    // Nothing shows it before the user keeps it.
    assert!(!app.product_images(product).unwrap()[0].cut_out());
    let pictures = app
        .cutout_look(product, image.id, 1080)
        .unwrap()
        .both()
        .unwrap();
    assert_ne!(pictures.cutout, pictures.card);
    let shown = decoded(&pictures.cutout);
    assert_eq!(shown.dimensions(), (1080, 1080));
    let red = shown.rows().filter(|row| {
        let mut row = row.clone();
        row.any(|pixel| pixel.0[..3] == RED)
    });
    assert!(red.count() > 800, "large enough to judge its edges");
    // As small as the panel shows them, made at that size.
    let look = |side| app.cutout_look(product, image.id, side).unwrap();
    let small = look(101).both().unwrap();
    for picture in [&small.cutout, &small.card] {
        assert_eq!(decoded(picture).dimensions(), (101, 101));
    }
    let small = decoded(&small.cutout);
    let red = small.rows().filter(|row| {
        let mut row = row.clone();
        row.any(|pixel| pixel.0[0] > 150 && pixel.0[1] < 90)
    });
    assert!(red.count() > 75, "as much of the picture as when large");
    let corner = |ground| {
        let large = decoded(&look(640).alone(ground).unwrap());
        assert_eq!(large.dimensions(), (640, 640));
        large.get_pixel(0, 0).0[0]
    };
    assert!(corner(CutoutGround::Dark) < 40 && corner(CutoutGround::Light) > 230);

    app.keep_product_cutout(product, image.id).unwrap();

    let kept = &app.product_images(product).unwrap()[0];
    assert!(kept.cut_out());
    assert_eq!(kept.picture, image.picture, "the user's file is untouched");
    let cutout = decoded(kept.cutout.as_ref().unwrap().bytes());
    // Cut to the product; its soft edge may hold a trace of the wall.
    assert!(cutout.width() < 400 && cutout.height() < 400);
    for pixel in cutout.pixels().filter(|pixel| pixel[3] > 0) {
        let color = &pixel.0[..3];
        assert!(color == RED || color == WALL, "not a color of the photo");
        assert!(pixel[3] < 128 || color == RED, "the wall came along");
    }
    let after = view(&app, product);
    assert!(after.kept && !after.offered && after.pending.is_none());
    // The one in use can still be looked at; there is nothing to compare.
    assert!(look(640).alone(CutoutGround::Light).is_ok());
    assert!(look(640).both().is_err());
    assert!(matches!(
        app.cut_out_product_photo(product, image.id),
        Err(CutoutError::NotOffered)
    ));

    app.remove_product_cutout(product, image.id).unwrap();
    assert!(!app.product_images(product).unwrap()[0].cut_out());
    assert!(view(&app, product).offered);
}

#[test]
fn staying_with_the_card_leaves_the_photo_as_it_was() {
    let s = Setup::new();
    let app = s.h.start();
    let (product, image) = with_photo(&app);
    done(&app, app.cut_out_product_photo(product, image.id).unwrap());
    app.discard_product_cutout(product, image.id).unwrap();
    assert_eq!(
        app.product_images(product).unwrap(),
        std::slice::from_ref(&image)
    );
    let now = view(&app, product);
    assert!(now.offered && now.pending.is_none());
    for refused in [
        app.keep_product_cutout(product, image.id),
        app.discard_product_cutout(product, image.id),
        app.remove_product_cutout(product, image.id),
    ] {
        assert!(matches!(refused, Err(CutoutError::NothingWaiting)));
    }
}

/// An ad whose second scene is a product shot of a photo.
fn ad(s: &Setup, app: &Bardo) -> (ProductId, VideoProject, ProductImage) {
    let (product, project, _) = narrated_ad(&s.h, app, &[]);
    let image = add_photo(app, product.id);
    plan_with(
        &s.h,
        app,
        &project,
        answer([
            ("drawn", -1),
            ("product_shot", 0),
            ("drawn", -1),
            ("end_card", 0),
        ]),
    );
    (product.id, project, image)
}

#[test]
fn a_kept_cutout_stands_in_the_ads_scenes_and_a_removed_one_is_a_card_again() {
    let s = Setup::new();
    let app = crate::ad_angles::testing::start(&s.h);
    let (product, project, image) = ad(&s, &app);
    let layout = |index: usize| {
        let plan = app.scenes(project.id).unwrap().plan.unwrap();
        let scene = &plan.scenes()[index];
        (scene.kind(), scene.shot().unwrap().layout)
    };
    let picture = || {
        let plan = app.scenes(project.id).unwrap().plan.unwrap();
        let file = plan.scenes()[1].picture().unwrap().to_owned();
        s.h.files.read(project.id, &file).unwrap()
    };
    if let Ok(job) = app.compose_missing_shots(project.id) {
        done(&app, job);
    }
    assert_eq!(
        layout(1),
        (SceneKind::ProductShot, Some(ProductLayout::Card))
    );
    let as_card = picture();

    done(&app, app.cut_out_product_photo(product, image.id).unwrap());
    // Waiting for a choice changes no scene.
    assert_eq!(app.compose_shots_of(project.id, image.id).unwrap(), None);
    app.keep_product_cutout(product, image.id).unwrap();
    let kinds = app.scene_kinds(project.id).unwrap();
    let shown = kinds.image(image.id).unwrap();
    assert_eq!(shown.layouts[0], ProductLayout::Cutout);
    assert!(shown.layouts.contains(&ProductLayout::Card));

    done(
        &app,
        app.compose_shots_of(project.id, image.id).unwrap().unwrap(),
    );
    assert_eq!(layout(1).1, Some(ProductLayout::Cutout));
    assert_eq!(layout(3).1, Some(ProductLayout::Cutout), "the end card too");
    let cut = decoded(&picture());
    assert!(cut.pixels().any(|pixel| pixel.0[..3] == RED));
    // Not one pixel of the wall behind the product came along.
    let (r, g, b) = (i32::from(WALL[0]), i32::from(WALL[1]), i32::from(WALL[2]));
    assert!(cut.pixels().all(|pixel| {
        let [x, y, z, _] = pixel.0.map(i32::from);
        (x - r).abs() + (y - g).abs() + (z - b).abs() > 24
    }));

    // The card may still be chosen for one scene, and shows the photo.
    let card = ShotLook {
        layout: Some(ProductLayout::Card),
        ..ShotLook::default()
    };
    done(
        &app,
        app.set_shot_look(project.id, 1, card).unwrap().unwrap(),
    );
    assert_eq!(decoded(&picture()), decoded(&as_card));

    app.set_shot_look(project.id, 1, ShotLook::default())
        .unwrap()
        .map(|job| done(&app, job));
    app.remove_product_cutout(product, image.id).unwrap();
    done(
        &app,
        app.compose_shots_of(project.id, image.id).unwrap().unwrap(),
    );
    assert_eq!(layout(1).1, Some(ProductLayout::Card));
}

#[test]
fn the_model_is_downloaded_once_and_then_used_offline() {
    let s = Setup::new();
    let app = s.h.start();
    let (product, image) = with_photo(&app);
    assert!(!app.has_cutout_model());
    done(&app, app.cut_out_product_photo(product, image.id).unwrap());
    assert!(app.has_cutout_model());
    assert_eq!(s.models.names(), [MODEL_FILE]);
    assert_eq!(s.downloads(), 1);

    // No network, and Bardo opened again.
    s.withdraw();
    drop(app);
    let app = s.h.start();
    app.discard_product_cutout(product, image.id).unwrap();
    done(&app, app.cut_out_product_photo(product, image.id).unwrap());
    assert!(view(&app, product).pending.is_some());
    assert_eq!(s.downloads(), 1);
}

#[test]
fn a_model_that_is_not_the_pinned_one_is_never_used() {
    let s = Setup::new();
    let app = s.h.start();
    let (product, image) = with_photo(&app);
    // As long as the real one, and another file.
    s.publish(b"a cutout modem");
    let job = wait_done(&app, app.cut_out_product_photo(product, image.id).unwrap());
    assert_eq!(job.failure().unwrap().kind, JobFailureKind::Checksum);
    assert_eq!(s.models.names(), Vec::<String>::new());
    assert_eq!(s.cutter().masks.load(Ordering::SeqCst), 0);
    assert!(!app.product_images(product).unwrap()[0].cut_out());

    // One damaged on the disk is downloaded again.
    s.publish(MODEL);
    s.models.put(MODEL_FILE, b"damaged");
    s.models.put("an-older-model.onnx", b"old");
    done(&app, app.cut_out_product_photo(product, image.id).unwrap());
    assert_eq!(s.models.names(), [MODEL_FILE]);
    let kept = s.models.open(MODEL_FILE).unwrap();
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut kept.unwrap(), &mut bytes).unwrap();
    assert_eq!(bytes, MODEL);
}

#[test]
fn a_download_that_fails_or_is_cancelled_leaves_the_card_and_no_file() {
    let s = Setup::new();
    let app = s.h.start();
    let (product, image) = with_photo(&app);
    s.withdraw();
    let job = wait_done(&app, app.cut_out_product_photo(product, image.id).unwrap());
    // Told at once, not after retries the user would wait through.
    assert_eq!(job.failure().unwrap().kind, JobFailureKind::ModelDownload);
    assert_eq!(s.models.names(), Vec::<String>::new());

    s.publish(MODEL);
    s.h.releases.hang.store(true, Ordering::SeqCst);
    let id = app.cut_out_product_photo(product, image.id).unwrap();
    until("it downloads", || {
        view(&app, product).step() == Some(CutoutStep::Downloading) && !s.models.names().is_empty()
    });
    assert!(matches!(
        app.cut_out_product_photo(product, image.id),
        Err(CutoutError::Busy)
    ));
    app.cancel_job(id).unwrap();
    until("the partial file is gone", || s.models.names().is_empty());
    let now = view(&app, product);
    assert_eq!(now.job.unwrap().state(), JobState::Cancelled);
    assert!(now.pending.is_none());
}

#[test]
fn a_cut_cancelled_while_it_runs_offers_nothing_and_lets_the_model_go() {
    let s = Setup::new();
    let app = s.h.start();
    let (product, image) = with_photo(&app);
    s.cutter().hang.store(true, Ordering::SeqCst);
    let id = app.cut_out_product_photo(product, image.id).unwrap();
    until("the model is loaded", || {
        s.cutter().loaded.load(Ordering::SeqCst) == 1
    });
    assert_eq!(view(&app, product).step(), Some(CutoutStep::Cutting));
    app.cancel_job(id).unwrap();
    s.cutter().hang.store(false, Ordering::SeqCst);
    until("the job let go", || {
        !app.work_busy(&Work::Cutout(image.id.to_string()))
    });
    assert_eq!(s.cutter().loaded.load(Ordering::SeqCst), 0);
    assert!(view(&app, product).pending.is_none());

    // And after one that ends well.
    done(&app, app.cut_out_product_photo(product, image.id).unwrap());
    assert_eq!(s.cutter().loaded.load(Ordering::SeqCst), 0);
}

#[test]
fn with_too_little_memory_nothing_starts_and_the_screen_says_so() {
    let s = Setup::new();
    let app = s.h.start();
    let (product, image) = with_photo(&app);
    s.cutter().free.store(NEEDED - 1, Ordering::SeqCst);
    let error = app.cut_out_product_photo(product, image.id).unwrap_err();
    assert!(matches!(
        error,
        CutoutError::LowMemory { needed: NEEDED, .. }
    ));
    let said = app.cutout_error_text(&error);
    assert!(said.contains("1.3 GB") && !said.contains('{'), "{said}");
    assert!(app.cutout_job(image.id).is_none(), "no job was made");
    assert_eq!(s.downloads(), 0);

    // Memory taken while the model came in.
    s.cutter().free.store(NEEDED, Ordering::SeqCst);
    s.h.releases.hang.store(true, Ordering::SeqCst);
    let id = app.cut_out_product_photo(product, image.id).unwrap();
    until("it downloads", || {
        view(&app, product).step() == Some(CutoutStep::Downloading)
    });
    s.cutter().free.store(1, Ordering::SeqCst);
    s.h.releases.hang.store(false, Ordering::SeqCst);
    let job = wait_done(&app, id);
    assert_eq!(job.failure().unwrap().kind, JobFailureKind::LowMemory);
    assert_eq!(s.cutter().masks.load(Ordering::SeqCst), 0);
}

#[test]
fn the_guard_suggests_the_card_and_the_user_may_overrule_it() {
    let s = Setup::new();
    let app = s.h.start();
    let (product, image) = with_photo(&app);
    *s.cutter().mask.lock().unwrap() = boxed(0, 8, 40, 56);
    done(&app, app.cut_out_product_photo(product, image.id).unwrap());
    let pending = view(&app, product).pending.unwrap();
    assert_eq!(pending.doubts, [CutoutDoubt::RunsToEdge]);
    assert!(!pending.suggested());
    app.keep_product_cutout(product, image.id).unwrap();
    assert!(app.product_images(product).unwrap()[0].cut_out());
}

#[test]
fn a_photo_with_nothing_found_stays_a_card_and_says_why() {
    let s = Setup::new();
    let app = s.h.start();
    let (product, image) = with_photo(&app);
    *s.cutter().mask.lock().unwrap() = boxed(0, 0, 0, 0);
    let job = wait_done(&app, app.cut_out_product_photo(product, image.id).unwrap());
    assert_eq!(job.failure().unwrap().kind, JobFailureKind::NothingToCut);
    assert!(view(&app, product).pending.is_none());
}

#[test]
fn a_screen_is_never_cut_and_marking_one_drops_what_waits() {
    let s = Setup::new();
    let app = s.h.start();
    let (product, image) = with_photo(&app);
    done(&app, app.cut_out_product_photo(product, image.id).unwrap());
    app.set_product_image_kind(product, image.id, ProductImageKind::Screen)
        .unwrap();
    let now = view(&app, product);
    assert!(!now.offered && now.pending.is_none());
    assert!(matches!(
        app.cut_out_product_photo(product, image.id),
        Err(CutoutError::NotOffered)
    ));
    app.set_product_image_kind(product, image.id, ProductImageKind::Photo)
        .unwrap();
    assert!(view(&app, product).pending.is_none());

    // Marked while the cut runs: nothing is put up.
    s.cutter().hang.store(true, Ordering::SeqCst);
    let id = app.cut_out_product_photo(product, image.id).unwrap();
    until("the model is loaded", || {
        s.cutter().loaded.load(Ordering::SeqCst) == 1
    });
    app.set_product_image_kind(product, image.id, ProductImageKind::Screen)
        .unwrap();
    s.cutter().hang.store(false, Ordering::SeqCst);
    done(&app, id);
    app.set_product_image_kind(product, image.id, ProductImageKind::Photo)
        .unwrap();
    assert!(view(&app, product).pending.is_none());
}

#[test]
fn a_photo_removed_while_it_is_cut_is_let_go() {
    let s = Setup::new();
    let app = s.h.start();
    let (product, image) = with_photo(&app);
    s.cutter().hang.store(true, Ordering::SeqCst);
    let id = app.cut_out_product_photo(product, image.id).unwrap();
    until("the model is loaded", || {
        s.cutter().loaded.load(Ordering::SeqCst) == 1
    });
    app.remove_product_image(product, image.id).unwrap();
    s.cutter().hang.store(false, Ordering::SeqCst);
    done(&app, id);
    assert!(app.product_cutouts(product).unwrap().is_empty());
}

#[test]
fn one_cut_runs_at_a_time() {
    let s = Setup::new();
    let app = s.h.start();
    let (product, first) = with_photo(&app);
    let second = add_photo(&app, product);
    s.cutter().hang.store(true, Ordering::SeqCst);
    let one = app.cut_out_product_photo(product, first.id).unwrap();
    until("the first runs", || {
        s.cutter().loaded.load(Ordering::SeqCst) == 1
    });
    let two = app.cut_out_product_photo(product, second.id).unwrap();
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(s.cutter().loaded.load(Ordering::SeqCst), 1);
    assert_eq!(
        app.product_cutouts(product).unwrap()[1].step(),
        Some(CutoutStep::Waiting)
    );
    s.cutter().hang.store(false, Ordering::SeqCst);
    done(&app, one);
    done(&app, two);
    assert_eq!(s.downloads(), 1);
}

#[test]
fn a_cut_and_an_analysis_never_run_together() {
    let models = LocalModels::default();
    let (one, two) = (models.analyze(), models.analyze());
    assert!(one.is_some() && two.is_some(), "analyses run side by side");
    assert!(models.cut().is_none());
    drop((one, two));
    let cut = models.cut();
    assert!(cut.is_some());
    assert!(models.clone().analyze().is_none() && models.cut().is_none());
    drop(cut);
    assert!(models.analyze().is_some());
}

#[test]
fn a_cut_asked_for_during_an_analysis_waits_whatever_memory_that_takes() {
    let s = Setup::new();
    let app = s.h.start();
    let (product, image) = with_photo(&app);
    let analysis = app.local_models.analyze().unwrap();
    s.cutter().free.store(NEEDED / 4, Ordering::SeqCst);
    let id = app.cut_out_product_photo(product, image.id).unwrap();
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(view(&app, product).step(), Some(CutoutStep::Waiting));
    assert_eq!(s.downloads(), 0, "nothing is read or fetched meanwhile");

    drop(analysis);
    s.cutter().free.store(NEEDED, Ordering::SeqCst);
    done(&app, id);
    assert!(view(&app, product).pending.is_some());
}

#[test]
fn a_partial_model_goes_when_bardo_starts_and_never_during_a_download() {
    let s = Setup::new();
    let app = s.h.start();
    let (product, image) = with_photo(&app);
    // Another window is writing one.
    s.models.put("model.onnx.other.part", b"half");
    done(&app, app.cut_out_product_photo(product, image.id).unwrap());
    assert_eq!(s.models.names().len(), 2);
    drop(app);
    let _app = s.h.start();
    assert_eq!(s.models.names(), [MODEL_FILE]);
}
