//! `motion-guide-cpp` (#623): the installed C++ motion-guide engine, found
//! beside the installed `bardo.exe` as Bardo finds it, draws the starter
//! guide with each of its builds; the frames are held to the golden ones
//! every renderer must draw. No Bardo opens.

use anyhow::anyhow;
use bardo_domain::{GuidePass, MotionGuide};
use bardo_media::cpp_guide::{CppGuide, GuideDevice, HEIGHT, WIDTH};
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
    let mut engines = Vec::new();
    for engine in found.engines().to_vec() {
        let one = found.clone().only(engine);
        let mut hashes = Vec::new();
        let drawn = one.draw(
            &guide,
            GuidePass::Guide,
            WIDTH,
            HEIGHT,
            0..guide.frames(),
            &(),
            &mut |frame| {
                hashes.push(format!("{:016x}", fnv(frame)));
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
