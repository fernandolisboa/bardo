//! The Rust guide renderer against the spike's bytes (#606): the
//! processor path draws exactly what the spike's port drew, which the C++
//! engine matched byte for byte on Windows; the graphics-card path within
//! the spike's tolerance of it.

use std::cell::Cell;

use bardo_domain::{GuidePass, MotionGuide};

use super::*;

fn scene(name: &str) -> MotionGuide {
    let text = match name {
        "starter" => include_str!("../../../domain/src/motion_guide/scenes/starter.json"),
        "alpine" => include_str!("../../../domain/src/motion_guide/scenes/alpine.json"),
        "walk-door" => include_str!("../../../domain/src/motion_guide/scenes/walk-door.json"),
        "product-turn" => include_str!("../../../domain/src/motion_guide/scenes/product-turn.json"),
        "fog-reveal" => include_str!("../../../domain/src/motion_guide/scenes/fog-reveal.json"),
        other => panic!("no scene {other}"),
    };
    MotionGuide::parse(text).unwrap()
}

fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// FNV-1a of the RGB frames the spike's processor port wrote
/// (`motion-guide-probe render --renderer cpu`), per scene, pass, size and
/// frame.
#[rustfmt::skip]
const GOLDEN: &[(&str, &str, u32, u32, u32, u64)] = &[
    ("starter", "guide", 320, 180, 0, 0x14da0b0dace444af),
    ("starter", "guide", 320, 180, 48, 0xa3cca730b5af17f2),
    ("starter", "guide", 320, 180, 95, 0x88ea3a02745e7dcc),
    ("starter", "clean", 180, 320, 0, 0x3b6926b08bf8b40a),
    ("starter", "clean", 180, 320, 48, 0xb75607a5d07eefb5),
    ("starter", "clean", 180, 320, 95, 0xa574689338b7d196),
    ("starter", "wire", 320, 180, 0, 0xceee516200f7e427),
    ("starter", "wire", 320, 180, 48, 0x35c800560e1a966a),
    ("starter", "wire", 320, 180, 95, 0x9d53396a3455c843),
    ("starter", "depth", 180, 320, 0, 0x4b6d3e2214c26bd4),
    ("starter", "depth", 180, 320, 48, 0x2e8621243fc82ebd),
    ("starter", "depth", 180, 320, 95, 0x139d73a3dfffbcaf),
    ("starter", "ids", 320, 180, 0, 0xbc1bc43851dae949),
    ("starter", "ids", 320, 180, 48, 0x67005a9ed404adca),
    ("starter", "ids", 320, 180, 95, 0xb535338b470c238f),
    ("alpine", "guide", 180, 320, 0, 0x28150843983d6c2c),
    ("alpine", "guide", 180, 320, 60, 0x9f68c7212a205814),
    ("alpine", "guide", 180, 320, 119, 0xa194bc01c44b3f06),
    ("alpine", "clean", 320, 180, 0, 0xb2e5884dd9752b14),
    ("alpine", "clean", 320, 180, 60, 0xe90f147f2af7b379),
    ("alpine", "clean", 320, 180, 119, 0xdf555b6cddd3ed1c),
    ("alpine", "wire", 180, 320, 0, 0x39c2a6416b6b6df8),
    ("alpine", "wire", 180, 320, 60, 0x380eece8307ec5d8),
    ("alpine", "wire", 180, 320, 119, 0x0b1915315f05db9c),
    ("alpine", "depth", 320, 180, 0, 0x362944d8d4907437),
    ("alpine", "depth", 320, 180, 60, 0xce701b3f6b4a6919),
    ("alpine", "depth", 320, 180, 119, 0xe8d2a2881bc2bd29),
    ("alpine", "ids", 180, 320, 0, 0x9a438c3c578c44b8),
    ("alpine", "ids", 180, 320, 60, 0xadfc5a6758707163),
    ("alpine", "ids", 180, 320, 119, 0x7f7cc3e6b4895860),
    ("walk-door", "guide", 320, 180, 0, 0x5c67afc9087c1e20),
    ("walk-door", "guide", 320, 180, 84, 0x0a47b7847fad7b82),
    ("walk-door", "guide", 320, 180, 167, 0x00e0a60ab3d1783b),
    ("walk-door", "clean", 180, 320, 0, 0x9543af36bcef662f),
    ("walk-door", "clean", 180, 320, 84, 0x988620b11517ecaf),
    ("walk-door", "clean", 180, 320, 167, 0xf094ad81353dbfb1),
    ("walk-door", "wire", 320, 180, 0, 0x88be62d055f9d2e6),
    ("walk-door", "wire", 320, 180, 84, 0x79aa1ff3a22bedfe),
    ("walk-door", "wire", 320, 180, 167, 0xacfa8ddfa219eb99),
    ("walk-door", "depth", 180, 320, 0, 0x7d25dd2f2fa5e99a),
    ("walk-door", "depth", 180, 320, 84, 0x84be902eb43754f4),
    ("walk-door", "depth", 180, 320, 167, 0x76d56bd94d287592),
    ("walk-door", "ids", 320, 180, 0, 0x8cad41a82e065a15),
    ("walk-door", "ids", 320, 180, 84, 0xc6d145c497ab5eca),
    ("walk-door", "ids", 320, 180, 167, 0x7a11ec49f20aa8e4),
    ("product-turn", "guide", 180, 320, 0, 0x94eb254a879fb6df),
    ("product-turn", "guide", 180, 320, 72, 0x1c74c1c54ad49c78),
    ("product-turn", "guide", 180, 320, 143, 0x0424e1de5cb4c229),
    ("product-turn", "clean", 320, 180, 0, 0x3bc357baee553ccf),
    ("product-turn", "clean", 320, 180, 72, 0xa93f42b09c137fa8),
    ("product-turn", "clean", 320, 180, 143, 0xe19f7e5f729b638c),
    ("product-turn", "wire", 180, 320, 0, 0x07dd93238ef3f3a7),
    ("product-turn", "wire", 180, 320, 72, 0x1731636da7ec95cc),
    ("product-turn", "wire", 180, 320, 143, 0xc4c5e27bc26508ad),
    ("product-turn", "depth", 320, 180, 0, 0x1bd0e41435cc4d7c),
    ("product-turn", "depth", 320, 180, 72, 0xf90f5ca79347f97c),
    ("product-turn", "depth", 320, 180, 143, 0x7e33bb6104dc7adb),
    ("product-turn", "ids", 180, 320, 0, 0x9d3384cfe54f39e8),
    ("product-turn", "ids", 180, 320, 72, 0x135777c11f545c96),
    ("product-turn", "ids", 180, 320, 143, 0xab8816a9e8f6ac19),
    ("fog-reveal", "guide", 320, 180, 0, 0x4438385f7c7658c0),
    ("fog-reveal", "guide", 320, 180, 96, 0xe19b1eb85c0a8e88),
    ("fog-reveal", "guide", 320, 180, 191, 0x56886e80e78ab848),
    ("fog-reveal", "clean", 180, 320, 0, 0xafc320d43296375f),
    ("fog-reveal", "clean", 180, 320, 96, 0xa0b281f5006dc233),
    ("fog-reveal", "clean", 180, 320, 191, 0x529e1cebc802379c),
    ("fog-reveal", "wire", 320, 180, 0, 0x4cd136fca7da938a),
    ("fog-reveal", "wire", 320, 180, 96, 0x55fe4f78f98936a9),
    ("fog-reveal", "wire", 320, 180, 191, 0x4222c3c34772bff0),
    ("fog-reveal", "depth", 180, 320, 0, 0x75bdcf8c7ad627e0),
    ("fog-reveal", "depth", 180, 320, 96, 0xe6a5a4f92061f684),
    ("fog-reveal", "depth", 180, 320, 191, 0x3127e67e34128c35),
    ("fog-reveal", "ids", 320, 180, 0, 0xec88604346e5fbad),
    ("fog-reveal", "ids", 320, 180, 96, 0xa068e94a804b8811),
    ("fog-reveal", "ids", 320, 180, 191, 0xeb29c31d7f5e045d),
    ("starter", "guide", 1920, 1080, 48, 0xabb03419de08dd8a),
    ("walk-door", "wire", 1080, 1920, 84, 0x6de7811677edfa1e),
    ("alpine", "guide", 4096, 4096, 60, 0xf9ea185f4cc284ef),

];

fn frames_of(
    renderer: &dyn GuideRenderer,
    guide: &MotionGuide,
    pass: GuidePass,
    (w, h): (u32, u32),
    frames: Range<u32>,
) -> (GuideDevice, Vec<Vec<u8>>) {
    let mut out = vec![];
    let device = renderer
        .draw(guide, pass, w, h, frames, &(), &mut |f| {
            out.push(f.to_vec());
            Ok(())
        })
        .unwrap();
    (device, out)
}

#[test]
fn the_processor_draws_the_spikes_bytes() {
    let cpu = RustGuide::processor();
    for &(name, pass, w, h, frame, hash) in GOLDEN {
        let guide = scene(name);
        let pass = GuidePass::from_code(pass).unwrap();
        let (device, frames) = frames_of(&cpu, &guide, pass, (w, h), frame..frame + 1);
        assert_eq!(device, GuideDevice::Cpu);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].len(), (w * h * 3) as usize);
        assert_eq!(
            fnv(&frames[0]),
            hash,
            "{name} {pass:?} {w}x{h} frame {frame}"
        );
    }
}

#[test]
fn frames_drawn_on_four_threads_come_out_in_order() {
    let guide = scene("walk-door");
    let one = RustGuide::processor().with_threads(1);
    let four = RustGuide::processor().with_threads(4);
    let (_, alone) = frames_of(&one, &guide, GuidePass::Guide, (160, 90), 30..41);
    let (_, together) = frames_of(&four, &guide, GuidePass::Guide, (160, 90), 30..41);
    assert_eq!(alone.len(), 11);
    assert_eq!(alone, together);
    // And each is that frame drawn alone.
    let (_, tenth) = frames_of(&one, &guide, GuidePass::Guide, (160, 90), 40..41);
    assert_eq!(alone[10], tenth[0]);
}

/// Mean difference in levels, and the share of channels off by more than 8.
fn difference(a: &[u8], b: &[u8]) -> (f64, f64) {
    assert_eq!(a.len(), b.len());
    let mut sum = 0u64;
    let mut far = 0usize;
    for (x, y) in a.iter().zip(b) {
        let d = x.abs_diff(*y);
        sum += u64::from(d);
        far += usize::from(d > 8);
    }
    (sum as f64 / a.len() as f64, far as f64 / a.len() as f64)
}

/// wgpu's adapter, software ones included; `None` where there is none and
/// a test may not insist on one. Windows always has one (WARP).
fn card() -> Option<RustGuide> {
    let found = gpu::Adapter::find().is_some();
    if cfg!(windows) {
        assert!(found, "Windows offers at least WARP");
    }
    found.then(RustGuide::graphics_card)
}

#[test]
fn the_graphics_card_draws_within_the_spikes_tolerance_of_the_processor() {
    let Some(card) = card() else {
        eprintln!("no graphics adapter here: the graphics-card path is checked on Windows");
        return;
    };
    let cpu = RustGuide::processor();
    let names = [
        "starter",
        "alpine",
        "walk-door",
        "product-turn",
        "fog-reveal",
    ];
    for (i, name) in names.into_iter().enumerate() {
        let guide = scene(name);
        let middle = guide.frames() / 2;
        for pass in GuidePass::ALL {
            // Linux's llvmpipe takes coarser screen derivatives than WARP
            // or a card: its wire pass is further off (spike #606).
            if pass == GuidePass::Wire && !cfg!(windows) {
                continue;
            }
            let size = if i % 2 == 0 { (320, 180) } else { (180, 320) };
            // Ten frames: the ring of four comes back in order.
            let range = middle..middle + 10;
            let (device, drawn) = frames_of(&card, &guide, pass, size, range.clone());
            assert!(matches!(device, GuideDevice::Gpu(_)), "{device:?}");
            let (_, wanted) = frames_of(&cpu, &guide, pass, size, range);
            assert_eq!(drawn.len(), wanted.len());
            for (k, (a, b)) in drawn.iter().zip(&wanted).enumerate() {
                let (mean, far) = difference(a, b);
                assert!(
                    mean < 0.25 && far < 0.003,
                    "{name} {pass:?} frame {}: mean {mean:.4}, far {:.4} %",
                    middle as usize + k,
                    far * 100.0
                );
            }
        }
    }
}

#[test]
fn the_graphics_card_draws_tall_and_square_up_to_4096() {
    let Some(card) = card() else {
        return;
    };
    let guide = scene("starter");
    for size in [(1080, 1920), (4096, 4096)] {
        let (_, frames) = frames_of(&card, &guide, GuidePass::Guide, size, 48..49);
        assert_eq!(frames[0].len(), (size.0 * size.1 * 3) as usize);
    }
}

#[test]
fn sizes_past_the_limits_or_odd_are_refused() {
    let guide = scene("starter");
    let cpu = RustGuide::processor();
    for (w, h) in [(4098, 1080), (1920, 4098), (14, 14), (321, 180), (320, 181)] {
        let error = cpu
            .draw(&guide, GuidePass::Guide, w, h, 0..1, &(), &mut |_| Ok(()))
            .unwrap_err();
        assert!(matches!(error, GuideError::Size(_)), "{w}x{h}: {error}");
    }
    let error = cpu
        .draw(&guide, GuidePass::Guide, 320, 180, 90..97, &(), &mut |_| {
            Ok(())
        })
        .unwrap_err();
    assert!(matches!(error, GuideError::Renderer(_)), "{error}");
}

/// Stops once `after` frames are written; counts progress reports.
struct StopAfter<'a> {
    written: &'a Cell<u32>,
    after: u32,
    last: Cell<f32>,
}

impl Monitor for StopAfter<'_> {
    fn should_stop(&self) -> bool {
        self.written.get() >= self.after
    }

    fn progress(&self, fraction: f32) {
        assert!(fraction >= self.last.get());
        self.last.set(fraction);
    }
}

fn stops_within_a_frame(renderer: &dyn GuideRenderer) {
    let guide = scene("fog-reveal");
    let written = Cell::new(0);
    let monitor = StopAfter {
        written: &written,
        after: 7,
        last: Cell::new(0.0),
    };
    let error = renderer
        .draw(
            &guide,
            GuidePass::Guide,
            160,
            90,
            0..guide.frames(),
            &monitor,
            &mut |_| {
                written.set(written.get() + 1);
                Ok(())
            },
        )
        .unwrap_err();
    assert!(matches!(error, GuideError::Cancelled), "{error}");
    assert_eq!(written.get(), 7);
    assert!((monitor.last.get() - 7.0 / guide.frames() as f32).abs() < 1e-6);
}

#[test]
fn cancel_stops_within_a_frame_on_the_processor() {
    stops_within_a_frame(&RustGuide::processor());
}

#[test]
fn cancel_stops_within_a_frame_on_the_graphics_card() {
    if let Some(card) = card() {
        stops_within_a_frame(&card);
    }
}

#[test]
fn a_sink_that_fails_stops_the_drawing() {
    let guide = scene("starter");
    let mut calls = 0;
    let error = RustGuide::processor()
        .draw(&guide, GuidePass::Guide, 160, 90, 0..96, &(), &mut |_| {
            calls += 1;
            Err(MediaError::Parse("the encoder went away".into()))
        })
        .unwrap_err();
    assert!(matches!(error, GuideError::Media(_)), "{error}");
    assert_eq!(calls, 1);
}

#[test]
fn a_contact_sheet_holds_each_shots_first_frame() {
    let guide = scene("walk-door");
    let cpu = RustGuide::processor();
    let starts = guide.shot_starts();
    assert!(starts.len() >= 2);
    for size in [(1920, 1080), (1080, 1920)] {
        let sheet = contact_sheet(&cpu, &guide, GuidePass::Guide, size, &()).unwrap();
        let (tw, th) = sheet.tile;
        assert_eq!(tw.max(th), SHEET_TILE);
        assert_eq!(sheet.tiles.len(), starts.len());
        assert_eq!(sheet.width, tw * starts.len().min(4) as u32);
        assert_eq!(sheet.rgb.len(), (sheet.width * sheet.height * 3) as usize);
        for (k, &start) in starts.iter().enumerate() {
            let (_, frame) = frames_of(&cpu, &guide, GuidePass::Guide, (tw, th), start..start + 1);
            let (x0, y0) = sheet.tiles[k];
            for y in [0, th / 2, th - 1] {
                let at = (((y0 + y) * sheet.width + x0) * 3) as usize;
                let row = (y * tw * 3) as usize;
                assert_eq!(
                    &sheet.rgb[at..at + (tw * 3) as usize],
                    &frame[0][row..row + (tw * 3) as usize]
                );
            }
        }
    }
}

#[test]
fn a_sheets_pictures_keep_the_guides_shape() {
    assert_eq!(sheet_tile((1920, 1080)), (640, 360));
    assert_eq!(sheet_tile((1080, 1920)), (360, 640));
    assert_eq!(sheet_tile((320, 180)), (320, 180));
    assert_eq!(sheet_tile((4096, 16)), (640, 16));
}

#[test]
fn a_sheets_size_follows_its_shots_in_rows_of_four() {
    assert_eq!(sheet_size((1080, 1920), 1), (360, 640));
    assert_eq!(sheet_size((1080, 1920), 3), (1080, 640));
    assert_eq!(sheet_size((1080, 1920), 4), (1440, 640));
    assert_eq!(sheet_size((1080, 1920), 5), (1440, 1280));
    assert_eq!(sheet_size((1920, 1080), 9), (2560, 1080));
}
