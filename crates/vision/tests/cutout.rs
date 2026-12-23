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
        let (covered, doubts) = cut(name);
        assert!((0.03..0.85).contains(&covered), "{name}: {covered}");
        assert_eq!(doubts, [], "{name}");
    }
    #[cfg(target_os = "linux")]
    {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let read = |field: &str| -> u64 {
            let line = status.lines().find(|line| line.starts_with(field)).unwrap();
            1024 * line
                .split_whitespace()
                .nth(1)
                .unwrap()
                .parse::<u64>()
                .unwrap()
        };
        let (peak, after) = (read("VmHWM:"), read("VmRSS:"));
        println!("peak {} MB, after {} MB", peak >> 20, after >> 20);
        assert!(
            peak < bardo_vision::CUTOUT_MEMORY,
            "{peak} bytes at the most"
        );
        assert!(after < peak / 2, "{after} of {peak} bytes stayed");
    }
}
