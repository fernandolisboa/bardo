//! `motion-guide-cpp` (#623): the installed C++ motion-guide engine, found
//! beside the installed `bardo.exe` as Bardo finds it, draws the starter
//! guide with each of its builds. The processor build is held to the
//! golden frames (the Rust CPU path's bytes); Direct3D 11 to the processor's
//! frames, which it may differ from only on triangle edges (spike #606).
//! No Bardo opens.

use anyhow::anyhow;
use bardo_domain::{GuidePass, MotionGuide};
use bardo_media::cpp_guide::{CppEngine, CppGuide, HEIGHT, WIDTH};
use bardo_media::motion_guide::GuideDevice;
use serde_json::{Value, json};

const STARTER: &str = include_str!("../../domain/src/motion_guide/scenes/starter.json");
const GOLDEN: &str = include_str!("../../media/tests/fixtures/motion-guide-golden.txt");

fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

pub fn motion_guide_cpp() -> anyhow::Result<Value> {
    let found = match CppGuide::locate() {
        Ok(found) => found,
        Err(error) => return Ok(json!({ "available": false, "error": error.to_string() })),
    };
    let guide = MotionGuide::parse(STARTER).map_err(|e| anyhow!("{e}"))?;
    let golden: Vec<(u32, &str)> = GOLDEN
        .lines()
        .filter_map(
            |line| match line.split_whitespace().collect::<Vec<_>>()[..] {
                ["starter", "guide", frame, hash] => Some((frame.parse().ok()?, hash)),
                _ => None,
            },
        )
        .collect();
    // Every eighth frame of the processor's, kept to compare Direct3D's to.
    let kept = |frame: usize| frame.is_multiple_of(8);
    let mut reference: Vec<Vec<u8>> = Vec::new();
    let mut engines = Vec::new();
    let mut order = found.engines().to_vec();
    order.sort_by_key(|e| *e != CppEngine::Processor);
    for engine in order {
        let one = found.clone().only(engine);
        let mut hashes = Vec::new();
        let mut worst = (0.0f64, 0.0f64);
        let mut compared = 0;
        let drawn = one.draw(
            &guide,
            GuidePass::Guide,
            WIDTH,
            HEIGHT,
            0..guide.frames(),
            &(),
            &mut |frame| {
                let index = hashes.len();
                hashes.push(format!("{:016x}", fnv(frame)));
                if kept(index) {
                    if engine == CppEngine::Processor {
                        reference.push(frame.to_vec());
                    } else if let Some(cpu) = reference.get(index / 8) {
                        let (mean, off) = difference(cpu, frame);
                        worst = (worst.0.max(mean), worst.1.max(off));
                        compared += 1;
                    }
                }
                Ok(())
            },
        );
        let matching = golden
            .iter()
            .filter(|(frame, hash)| hashes.get(*frame as usize).map(String::as_str) == Some(*hash))
            .count();
        engines.push(json!({
            "engine": engine.folder(),
            "device": match &drawn {
                Ok(GuideDevice::Gpu(name)) => json!(name),
                Ok(GuideDevice::Cpu) => json!("processor"),
                Err(_) => Value::Null,
            },
            "error": drawn.err().map(|e| e.to_string()),
            "frames": hashes.len(),
            "golden": golden.len(),
            "matching": matching,
            "compared": compared,
            "mean_difference": worst.0,
            "pixels_off": worst.1,
        }));
    }
    let tall = found
        .draw(&guide, GuidePass::Guide, 1080, 1920, 0..1, &(), &mut |_| {
            Ok(())
        })
        .err()
        .map(|e| e.to_string());
    Ok(json!({
        "available": true,
        "frames": guide.frames(),
        "engines": engines,
        "tall": tall,
    }))
}

/// Mean absolute difference per byte (of 255), and the share of pixels with
/// a channel off by more than 8.
fn difference(a: &[u8], b: &[u8]) -> (f64, f64) {
    let mut sum = 0u64;
    let mut off = 0u64;
    for (p, q) in a.as_chunks::<3>().0.iter().zip(b.as_chunks::<3>().0) {
        let mut any = false;
        for (x, y) in p.iter().zip(q) {
            let d = x.abs_diff(*y);
            sum += u64::from(d);
            any |= d > 8;
        }
        off += u64::from(any);
    }
    (
        sum as f64 / a.len() as f64,
        off as f64 / (a.len() / 3) as f64,
    )
}
