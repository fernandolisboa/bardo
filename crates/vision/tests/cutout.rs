//! The cutout model on real photos (CC0, `spikes/cutout-probe/photos`),
//! through the app's own path: the photo made upright and small, the
//! mask, what the guard reads in it, and the picture cut out. Needs the
//! file `cutout.toml` pins where `BARDO_CUTOUT_MODEL` points, so the
//! `cutout-models` workflow runs it, on the file it has just converted.
//! `BARDO_CUTOUT_OUT` keeps the pictures.

use std::path::{Path, PathBuf};
use std::time::Instant;

use bardo_domain::{CutoutDoubt, ProductCutter as _, ShotComposer as _};
use bardo_media::ProductShots;
use bardo_vision::OnnxCutter;

/// How much of the frame the cutout covers and what the guard says of it.
fn cut(name: &str) -> (f64, Vec<CutoutDoubt>) {
    let model = PathBuf::from(std::env::var_os("BARDO_CUTOUT_MODEL").expect("the model"));
    let photo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../spikes/cutout-probe/photos")
        .join(name);
    let photo = std::fs::read(photo).expect("the photo");
    let cutter = OnnxCutter::new();
    let started = Instant::now();
    let size = cutter.model().input;
    let mask = cutter
        .mask(&model, &ProductShots.cutout_photo(&photo, size).unwrap())
        .expect("a mask");
    let took = started.elapsed();
    let doubts = mask.doubts();
    let covered = mask
        .alpha()
        .iter()
        .map(|alpha| f64::from(*alpha))
        .sum::<f64>()
        / mask.alpha().len() as f64;
    if let Some(png) = ProductShots.cut_out(&photo, &mask).unwrap()
        && let Some(out) = std::env::var_os("BARDO_CUTOUT_OUT")
    {
        std::fs::write(Path::new(&out).join(name).with_extension("png"), png).unwrap();
    }
    println!(
        "{name}: {took:.1?}, {:.0}% of the photo, {doubts:?}",
        covered * 100.0
    );
    (covered, doubts)
}

#[test]
#[ignore = "needs the converted cutout model; the cutout-models workflow runs it"]
fn products_on_a_plain_ground_are_cut_and_the_memory_fits() {
    for name in ["bottle-1.jpg", "glass-4.jpg", "plain-1.jpg", "white-3.jpg"] {
        #[cfg(target_os = "linux")]
        let before = {
            // The peak counts from here: what the app looks for is the
            // memory one cut adds to what the process already holds.
            std::fs::write("/proc/self/clear_refs", "5").unwrap();
            memory("VmRSS:")
        };
        let (covered, doubts) = cut(name);
        assert!((0.03..0.85).contains(&covered), "{name}: {covered}");
        assert_eq!(doubts, [], "{name}");
        #[cfg(target_os = "linux")]
        {
            let added = memory("VmHWM:").saturating_sub(before);
            let stayed = memory("VmRSS:") >> 20;
            println!("{name}: added {} MB, {stayed} MB after", added >> 20);
            assert!(
                added < bardo_vision::CUTOUT_MEMORY,
                "{name} added {added} bytes"
            );
            // Left to itself, glibc keeps a different share of what was
            // freed on every run. Told to give large blocks back, what
            // stays is what the cutter kept, and that has to be no model.
            if std::env::var_os("MALLOC_MMAP_THRESHOLD_").is_some() {
                assert!(stayed < 400, "{name}: {stayed} MB stayed");
            }
        }
    }
}

/// One of this process's memory figures, in bytes.
#[cfg(target_os = "linux")]
fn memory(field: &str) -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|line| line.starts_with(field)).unwrap();
    let kilobytes = line.split_whitespace().nth(1).unwrap();
    1024 * kilobytes.parse::<u64>().unwrap()
}
