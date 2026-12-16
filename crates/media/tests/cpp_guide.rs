//! The C++ motion-guide engine as a sidecar (#623): how Bardo finds it,
//! starts it and reads its frames, against the stand-in `film-standin`
//! (`standin/film.rs`); and, where the real engine is built (`cargo xtask
//! build-motion-guide`, Windows CI), its frames against the golden ones.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use bardo_domain::{GuidePass, MotionGuide};

use bardo_media::cpp_guide::{CppEngine, CppGuide, DIR_VARIABLE, HEIGHT, WIDTH};
use bardo_media::ffmpeg::{MediaError, Monitor};
use bardo_media::motion_guide::{GuideDevice, GuideError};

const FRAME: usize = (WIDTH * HEIGHT * 3) as usize;

fn scene(name: &str) -> &'static str {
    match name {
        "starter" => include_str!("../../domain/src/motion_guide/scenes/starter.json"),
        "alpine" => include_str!("../../domain/src/motion_guide/scenes/alpine.json"),
        "walk-door" => include_str!("../../domain/src/motion_guide/scenes/walk-door.json"),
        "product-turn" => include_str!("../../domain/src/motion_guide/scenes/product-turn.json"),
        "fog-reveal" => include_str!("../../domain/src/motion_guide/scenes/fog-reveal.json"),
        other => panic!("no scene {other}"),
    }
}

fn starter() -> MotionGuide {
    MotionGuide::parse(scene("starter")).unwrap()
}

/// An engine folder of the stand-in, with the files the real one holds,
/// and the scenario's files.
fn engine(root: &Path, engine: CppEngine, scenario: &[(&str, &str)]) -> PathBuf {
    let dir = root.join(engine.folder());
    std::fs::create_dir_all(&dir).unwrap();
    for name in engine.files() {
        if name.starts_with("film") {
            std::fs::copy(env!("CARGO_BIN_EXE_film-standin"), dir.join(&name)).unwrap();
        } else {
            std::fs::write(dir.join(&name), &name).unwrap();
        }
    }
    for (name, text) in scenario {
        std::fs::write(dir.join(name), text).unwrap();
    }
    dir
}

fn log(dir: &Path, name: &str) -> Option<String> {
    std::fs::read_to_string(dir.join("log").join(name)).ok()
}

#[derive(Default)]
struct Watch {
    progress: std::sync::Mutex<Vec<f32>>,
    stop_after: Option<usize>,
    frames: AtomicUsize,
}

impl Monitor for Watch {
    fn should_stop(&self) -> bool {
        self.stop_after
            .is_some_and(|n| self.frames.load(Ordering::SeqCst) >= n)
    }
    fn progress(&self, fraction: f32) {
        self.progress.lock().unwrap().push(fraction);
    }
}

/// Draws `frames` of `guide` and keeps the first byte of each frame.
fn draw(
    guide_dir: &Path,
    guide: &MotionGuide,
    pass: GuidePass,
    frames: std::ops::Range<u32>,
    watch: &Watch,
) -> (Result<GuideDevice, GuideError>, Vec<u8>) {
    let cpp = CppGuide::in_dir(guide_dir).unwrap();
    let mut seen = Vec::new();
    let result = cpp.draw(guide, pass, WIDTH, HEIGHT, frames, watch, &mut |frame| {
        assert_eq!(frame.len(), FRAME);
        assert!(frame.iter().all(|b| *b == frame[0]));
        seen.push(frame[0]);
        watch.frames.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    (result, seen)
}

#[test]
fn it_draws_only_1920_by_1080_and_says_so() {
    let temp = tempfile::tempdir().unwrap();
    let d3d = engine(temp.path(), CppEngine::Direct3D11, &[]);
    let cpp = CppGuide::in_dir(temp.path()).unwrap();
    let error = cpp
        .draw(
            &starter(),
            GuidePass::Guide,
            1080,
            1920,
            0..1,
            &(),
            &mut |_| panic!("no frame"),
        )
        .unwrap_err();
    match error {
        GuideError::Size(text) => {
            assert!(text.contains("1920 × 1080"), "{text}");
            assert!(text.contains("1080 × 1920"), "{text}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(log(&d3d, "args.txt"), None, "nothing was started");
}

#[test]
fn it_draws_from_the_engine_in_its_own_folder() {
    let temp = tempfile::tempdir().unwrap();
    let d3d = engine(
        temp.path(),
        CppEngine::Direct3D11,
        &[("adapter.txt", "Stand-in Card 9000")],
    );
    engine(temp.path(), CppEngine::Processor, &[]);
    let guide = starter();
    let watch = Watch::default();
    let (result, seen) = draw(temp.path(), &guide, GuidePass::Guide, 3..7, &watch);
    assert_eq!(
        result.unwrap(),
        GuideDevice::Gpu("Stand-in Card 9000".into())
    );
    assert_eq!(seen, [3, 4, 5, 6]);
    assert_eq!(log(&d3d, "args.txt").unwrap(), "3\n4\n0\n0");
    let cwd = log(&d3d, "cwd.txt").unwrap();
    assert!(
        cwd.contains("preview.hlsl"),
        "started in its own folder: {cwd}"
    );
    let sent = log(&d3d, "scene.json").unwrap();
    assert_eq!(
        MotionGuide::parse(&sent).unwrap(),
        guide,
        "the checked guide"
    );
    let progress = watch.progress.lock().unwrap().clone();
    assert_eq!(progress.last(), Some(&1.0));
    assert!(progress.windows(2).all(|w| w[0] <= w[1]), "{progress:?}");
}

#[test]
fn each_pass_is_the_engines_layer_and_clean_flag() {
    let temp = tempfile::tempdir().unwrap();
    let d3d = engine(temp.path(), CppEngine::Direct3D11, &[]);
    let guide = starter();
    for (pass, args) in [
        (GuidePass::Guide, "0\n1\n0\n0"),
        (GuidePass::Clean, "0\n1\n0\n1"),
        (GuidePass::Wire, "0\n1\n1\n0"),
        (GuidePass::Depth, "0\n1\n2\n0"),
        (GuidePass::Ids, "0\n1\n3\n0"),
    ] {
        let (result, _) = draw(temp.path(), &guide, pass, 0..1, &Watch::default());
        result.unwrap();
        assert_eq!(log(&d3d, "args.txt").unwrap(), args, "{pass:?}");
    }
}

#[test]
fn without_a_usable_direct3d_device_the_processor_draws() {
    let temp = tempfile::tempdir().unwrap();
    engine(
        temp.path(),
        CppEngine::Direct3D11,
        &[("fail-start.txt", "Direct3D error 0x887A0004, line 74")],
    );
    let cpu = engine(temp.path(), CppEngine::Processor, &[]);
    let (result, seen) = draw(
        temp.path(),
        &starter(),
        GuidePass::Guide,
        0..2,
        &Watch::default(),
    );
    assert_eq!(result.unwrap(), GuideDevice::Cpu);
    assert_eq!(seen, [0, 1], "no frame from the failed start");
    assert!(log(&cpu, "args.txt").is_some());
}

#[test]
fn a_failure_after_the_first_frame_is_an_error_not_a_second_try() {
    let temp = tempfile::tempdir().unwrap();
    engine(
        temp.path(),
        CppEngine::Direct3D11,
        &[("fail-after.txt", "2")],
    );
    let cpu = engine(temp.path(), CppEngine::Processor, &[]);
    let (result, seen) = draw(
        temp.path(),
        &starter(),
        GuidePass::Guide,
        0..5,
        &Watch::default(),
    );
    match result.unwrap_err() {
        GuideError::Renderer(text) => assert!(text.contains("Geometry failed"), "{text}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(seen, [0, 1]);
    assert_eq!(log(&cpu, "args.txt"), None, "the processor was not started");
}

#[test]
fn both_engines_failing_to_start_says_why() {
    let temp = tempfile::tempdir().unwrap();
    engine(
        temp.path(),
        CppEngine::Direct3D11,
        &[("fail-start.txt", "Direct3D error")],
    );
    engine(
        temp.path(),
        CppEngine::Processor,
        &[("fail-start.txt", "Cannot open frame output")],
    );
    let (result, _) = draw(
        temp.path(),
        &starter(),
        GuidePass::Guide,
        0..2,
        &Watch::default(),
    );
    match result.unwrap_err() {
        GuideError::Renderer(text) => {
            assert!(text.contains("Direct3D error"), "{text}");
            assert!(text.contains("Cannot open frame output"), "{text}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_guide_the_film_refuses_is_not_drawn_again() {
    let temp = tempfile::tempdir().unwrap();
    engine(
        temp.path(),
        CppEngine::Direct3D11,
        &[("refuse.txt", "Scene -: expected a number")],
    );
    let cpu = engine(temp.path(), CppEngine::Processor, &[]);
    let (result, _) = draw(
        temp.path(),
        &starter(),
        GuidePass::Guide,
        0..2,
        &Watch::default(),
    );
    match result.unwrap_err() {
        GuideError::Renderer(text) => assert!(text.contains("expected a number"), "{text}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(log(&cpu, "args.txt"), None, "the processor was not started");
}

#[test]
fn a_film_that_lingers_after_its_frames_is_ended() {
    let temp = tempfile::tempdir().unwrap();
    engine(temp.path(), CppEngine::Direct3D11, &[("hang.txt", "60000")]);
    let started = std::time::Instant::now();
    let (result, seen) = draw(
        temp.path(),
        &starter(),
        GuidePass::Guide,
        0..2,
        &Watch::default(),
    );
    assert!(matches!(result, Ok(GuideDevice::Gpu(_))), "{result:?}");
    assert_eq!(seen, [0, 1]);
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
}

#[test]
fn a_relative_folder_still_starts_the_film() {
    let temp = tempfile::tempdir().unwrap();
    engine(temp.path(), CppEngine::Processor, &[]);
    let here = std::env::current_dir().unwrap();
    let relative = pathdiff(temp.path(), &here);
    let (result, seen) = draw(
        &relative,
        &starter(),
        GuidePass::Guide,
        0..1,
        &Watch::default(),
    );
    assert_eq!(result.unwrap(), GuideDevice::Cpu);
    assert_eq!(seen, [0]);
}

/// `to` written relative to `from`, through `..` as far as needed.
fn pathdiff(to: &Path, from: &Path) -> PathBuf {
    let to: Vec<_> = to.components().collect();
    let from: Vec<_> = from.components().collect();
    let common = to.iter().zip(&from).take_while(|(a, b)| a == b).count();
    let mut out = PathBuf::new();
    for _ in common..from.len() {
        out.push("..");
    }
    for c in &to[common..] {
        out.push(c);
    }
    out
}

#[test]
fn cancel_stops_the_engine_between_frames() {
    let temp = tempfile::tempdir().unwrap();
    engine(temp.path(), CppEngine::Direct3D11, &[("slow.txt", "300")]);
    let watch = Watch {
        stop_after: Some(1),
        ..Watch::default()
    };
    let started = std::time::Instant::now();
    let (result, seen) = draw(temp.path(), &starter(), GuidePass::Guide, 0..90, &watch);
    assert!(matches!(result, Err(GuideError::Cancelled)), "{result:?}");
    assert_eq!(seen, [0]);
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
}

#[test]
fn a_sink_that_fails_stops_the_engine() {
    let temp = tempfile::tempdir().unwrap();
    engine(temp.path(), CppEngine::Direct3D11, &[]);
    let cpp = CppGuide::in_dir(temp.path()).unwrap();
    let mut calls = 0;
    let result = cpp.draw(
        &starter(),
        GuidePass::Guide,
        WIDTH,
        HEIGHT,
        0..20,
        &(),
        &mut |_| {
            calls += 1;
            Err(MediaError::Cancelled)
        },
    );
    assert!(
        matches!(result, Err(GuideError::Media(MediaError::Cancelled))),
        "{result:?}"
    );
    assert_eq!(calls, 1);
}

#[test]
fn frames_past_the_guide_are_refused() {
    let temp = tempfile::tempdir().unwrap();
    engine(temp.path(), CppEngine::Direct3D11, &[]);
    let guide = starter();
    for frames in [
        0..0,
        0..guide.frames() + 1,
        guide.frames()..guide.frames() + 1,
    ] {
        let (result, seen) = draw(
            temp.path(),
            &guide,
            GuidePass::Guide,
            frames.clone(),
            &Watch::default(),
        );
        assert!(
            matches!(result, Err(GuideError::Renderer(_))),
            "{frames:?}: {result:?}"
        );
        assert!(seen.is_empty());
    }
}

#[test]
fn a_missing_engine_reads_as_unavailable() {
    let temp = tempfile::tempdir().unwrap();
    match CppGuide::in_dir(&temp.path().join("nowhere")) {
        Err(GuideError::Unavailable(text)) => assert!(text.contains("nowhere"), "{text}"),
        other => panic!("{other:?}"),
    }
    // An engine folder missing one of its files does not count.
    let d3d = engine(temp.path(), CppEngine::Direct3D11, &[]);
    std::fs::remove_file(d3d.join(&CppEngine::Direct3D11.files()[0])).unwrap();
    assert!(matches!(
        CppGuide::in_dir(temp.path()),
        Err(GuideError::Unavailable(_))
    ));
    engine(temp.path(), CppEngine::Processor, &[]);
    assert_eq!(
        CppGuide::in_dir(temp.path()).unwrap().engines(),
        [CppEngine::Processor]
    );
}

fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// The real engine, built by `cargo xtask build-motion-guide` into the
/// folder [`DIR_VARIABLE`] names (`.cargo/config.toml`: `.motion-guide`).
/// Windows CI builds it and sets `BARDO_REQUIRE_MOTION_GUIDE`, so there a
/// missing engine fails instead of skipping.
fn built_engine() -> Option<PathBuf> {
    let dir = std::env::var_os(DIR_VARIABLE).map(PathBuf::from)?;
    match CppGuide::in_dir(&dir) {
        Ok(_) => Some(dir),
        Err(error) => {
            assert!(
                std::env::var_os("BARDO_REQUIRE_MOTION_GUIDE").is_none(),
                "the C++ engine must be built here: {error}"
            );
            eprintln!("skipped: no C++ engine built ({error})");
            None
        }
    }
}

#[test]
fn the_processor_build_draws_the_golden_frames() {
    // The Rust CPU path's bytes (spike #606: the C++ processor engine drew
    // them byte for byte, with MSVC and with g++).
    let Some(dir) = built_engine() else { return };
    let golden = include_str!("fixtures/motion-guide-golden.txt");
    let mut checked = 0;
    {
        let engine = CppEngine::Processor;
        let one = CppGuide::in_dir(&dir).unwrap().only(engine);
        let mut wrong = Vec::new();
        for line in golden.lines().filter(|l| !l.starts_with('#')) {
            let parts: Vec<&str> = line.split_whitespace().collect();
            let [name, pass, frame, hash] = parts[..] else {
                panic!("{line}")
            };
            let guide = MotionGuide::parse(scene(name)).unwrap();
            let pass = GuidePass::from_code(pass).unwrap();
            let frame: u32 = frame.parse().unwrap();
            let mut got = None;
            one.draw(
                &guide,
                pass,
                WIDTH,
                HEIGHT,
                frame..frame + 1,
                &(),
                &mut |f| {
                    got = Some(format!("{:016x}", fnv(f)));
                    Ok(())
                },
            )
            .unwrap_or_else(|e| panic!("{engine:?} {line}: {e:?}"));
            if got.as_deref() != Some(hash) {
                wrong.push(format!("{line}: got {got:?}"));
            }
            checked += 1;
        }
        assert!(
            wrong.is_empty(),
            "{engine:?} differs:\n{}",
            wrong.join("\n")
        );
    }
    assert!(checked > 0);
}

#[test]
fn direct3d_differs_from_the_processor_only_on_edges() {
    // Spike #606: between the CPU and GPU paths the mean difference was
    // under 0.005 of 255, and at most 0.03 % of a frame's pixels were off
    // by more than 8, all on triangle edges. Held here with some margin,
    // wherever Direct3D 11 starts (the runner's software device included).
    let Some(dir) = built_engine() else { return };
    let cpp = CppGuide::in_dir(&dir).unwrap();
    if !cpp.engines().contains(&CppEngine::Direct3D11) {
        assert!(
            std::env::var_os("BARDO_REQUIRE_MOTION_GUIDE").is_none() || !cfg!(windows),
            "Windows CI builds the Direct3D 11 engine"
        );
        return;
    }
    for name in ["starter", "walk-door", "fog-reveal"] {
        let guide = MotionGuide::parse(scene(name)).unwrap();
        let frames = 0..guide.frames().min(48);
        let mut cpu = Vec::new();
        cpp.clone()
            .only(CppEngine::Processor)
            .draw(
                &guide,
                GuidePass::Guide,
                WIDTH,
                HEIGHT,
                frames.clone(),
                &(),
                &mut |f| {
                    cpu.push(f.to_vec());
                    Ok(())
                },
            )
            .unwrap();
        let mut i = 0;
        let mut worst = (0.0f64, 0.0f64);
        cpp.clone()
            .only(CppEngine::Direct3D11)
            .draw(
                &guide,
                GuidePass::Guide,
                WIDTH,
                HEIGHT,
                frames,
                &(),
                &mut |f| {
                    let (mean, off) = difference(&cpu[i], f);
                    worst = (worst.0.max(mean), worst.1.max(off));
                    i += 1;
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(i, cpu.len());
        assert!(
            worst.0 < 0.02 && worst.1 < 0.001,
            "{name}: mean difference {:.4} of 255, {:.4} % of pixels off by more than 8",
            worst.0,
            worst.1 * 100.0
        );
    }
}

/// Mean absolute difference per byte, and the share of pixels with a
/// channel off by more than 8.
fn difference(a: &[u8], b: &[u8]) -> (f64, f64) {
    let mut sum = 0u64;
    let mut off = 0u64;
    for (p, q) in a.as_chunks::<3>().0.iter().zip(b.as_chunks::<3>().0) {
        let d: Vec<u8> = p.iter().zip(q).map(|(x, y)| x.abs_diff(*y)).collect();
        sum += d.iter().map(|x| u64::from(*x)).sum::<u64>();
        off += u64::from(d.iter().any(|x| *x > 8));
    }
    let pixels = (a.len() / 3) as f64;
    (sum as f64 / a.len() as f64, off as f64 / pixels)
}

#[test]
fn a_cycled_shape_repeats_in_the_engines_frames() {
    // The spike's engine had no `cycle`; Bardo's film reads it as the
    // domain's sampler does: a ball keyed for 12 frames, cycled.
    let Some(dir) = built_engine() else { return };
    let mut j: serde_json::Value = serde_json::from_str(scene("starter")).unwrap();
    let ball = &mut j["shapes"][2];
    let keys = ball["keys"].as_array().unwrap()[..13].to_vec();
    ball["keys"] = keys.into();
    ball["cycle"] = 12.into();
    // A still camera, so only the ball moves.
    let shot = &mut j["shots"][0];
    let first = shot["camera"][0].clone();
    shot["camera"] = serde_json::json!([first]);
    let guide = MotionGuide::parse(&j.to_string()).unwrap();
    let cpp = CppGuide::in_dir(&dir).unwrap();
    let mut hashes = Vec::new();
    cpp.draw(
        &guide,
        GuidePass::Ids,
        WIDTH,
        HEIGHT,
        0..40,
        &(),
        &mut |f| {
            hashes.push(fnv(f));
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(hashes[3], hashes[15]);
    assert_eq!(hashes[3], hashes[39]);
    assert_ne!(hashes[3], hashes[4]);
}
