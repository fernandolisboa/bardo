//! Tests of the guide format, its checks and its sampler. The golden
//! hashes come from the spike's sampler (`spikes/motion-guide-probe`,
//! #606), whose frames the C++ engine matched byte for byte on Windows: a
//! change here that moves a hash changes what both renderers draw.

use super::sample::{between, key_frame, shape_counts};
use super::*;

const STARTER: &str = include_str!("scenes/starter.json");

fn scene(name: &str) -> &'static str {
    match name {
        "starter" => STARTER,
        "alpine" => include_str!("scenes/alpine.json"),
        "walk-door" => include_str!("scenes/walk-door.json"),
        "product-turn" => include_str!("scenes/product-turn.json"),
        "fog-reveal" => include_str!("scenes/fog-reveal.json"),
        "trial-kitchen" => include_str!("scenes/trial-kitchen.json"),
        "trial-runner" => include_str!("scenes/trial-runner.json"),
        "trial-drone" => include_str!("scenes/trial-drone.json"),
        "trial-car" => include_str!("scenes/trial-car.json"),
        "trial-chess" => include_str!("scenes/trial-chess.json"),
        other => panic!("no scene {other}"),
    }
}

fn fnv(h: &mut u64, bytes: &[u8]) {
    for b in bytes {
        *h ^= u64::from(*b);
        *h = h.wrapping_mul(0x0100_0000_01b3);
    }
}

fn floats(h: &mut u64, xs: &[f32]) {
    for x in xs {
        fnv(h, &x.to_le_bytes());
    }
}

fn words(h: &mut u64, xs: &[u32]) {
    for x in xs {
        fnv(h, &x.to_le_bytes());
    }
}

/// FNV-1a over the frame's bytes in the engine's layout.
fn frame_hash(c: &FrameConstants, tris: &[GuideTriangle]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325;
    for q in [
        c.origin,
        c.forward,
        c.horizontal,
        c.vertical,
        c.sun,
        c.low,
        c.high,
    ] {
        floats(&mut h, &q);
    }
    words(&mut h, &[c.layer, c.shadow, c.pad[0], c.pad[1]]);
    for t in tris {
        floats(&mut h, &t.a);
        words(&mut h, &[t.color]);
        floats(&mut h, &t.b);
        words(&mut h, &[t.group]);
        floats(&mut h, &t.c);
    }
    h
}

#[rustfmt::skip]
const GOLDEN: &[(&str, &str, u32, u32, u32, usize, u64)] = &[
    ("starter", "guide", 1920, 1080, 0, 536, 0x0ae7d6956c5a06e6),
    ("starter", "guide", 1920, 1080, 48, 536, 0x73e283e4433738ec),
    ("starter", "guide", 1920, 1080, 95, 536, 0x99e0bc745d7dcb0a),
    ("starter", "clean", 1080, 1920, 0, 312, 0xce2d0911e6262fec),
    ("starter", "clean", 1080, 1920, 48, 312, 0xc0578f7e94b3f403),
    ("starter", "clean", 1080, 1920, 95, 312, 0xa7017d7b6d97913f),
    ("starter", "ids", 1920, 1080, 0, 536, 0xcd96ddb95914ba45),
    ("starter", "ids", 1920, 1080, 48, 536, 0x69306af6cad60ea7),
    ("starter", "ids", 1920, 1080, 95, 536, 0xd4dffafa07ca5695),
    ("alpine", "guide", 1920, 1080, 0, 3588, 0x178336d1f08707ab),
    ("alpine", "guide", 1920, 1080, 60, 3588, 0xb24f14a9434780c9),
    ("alpine", "guide", 1920, 1080, 119, 3588, 0xada2f907fdd533e7),
    ("alpine", "clean", 1080, 1920, 0, 3120, 0xd338c83d8d896afc),
    ("alpine", "clean", 1080, 1920, 60, 3120, 0xa239f43353127c28),
    ("alpine", "clean", 1080, 1920, 119, 3120, 0xa5eaba1e1d0bcc8a),
    ("alpine", "ids", 1920, 1080, 0, 3588, 0xba671c80355cfc10),
    ("alpine", "ids", 1920, 1080, 60, 3588, 0x5e5ec3adde014f7a),
    ("alpine", "ids", 1920, 1080, 119, 3588, 0xa86f1361f7107f54),
    ("walk-door", "guide", 1920, 1080, 0, 464, 0x1148ae26a2b5d8a1),
    ("walk-door", "guide", 1920, 1080, 84, 464, 0xcd26ce32923f5b3e),
    ("walk-door", "guide", 1920, 1080, 167, 464, 0xb4f4a6adc64126d3),
    ("walk-door", "clean", 1080, 1920, 0, 48, 0xb8e8a7ccef3244f6),
    ("walk-door", "clean", 1080, 1920, 84, 48, 0xabc2418ebe453809),
    ("walk-door", "clean", 1080, 1920, 167, 48, 0x7fd03d94ebddcb42),
    ("walk-door", "ids", 1920, 1080, 0, 464, 0x706a5f881dcdfdbe),
    ("walk-door", "ids", 1920, 1080, 84, 464, 0xc17418ce9c96cc25),
    ("walk-door", "ids", 1920, 1080, 167, 464, 0x2c1ed4119f659fc0),
    ("product-turn", "guide", 1920, 1080, 0, 252, 0x49401e3e59dafcb3),
    ("product-turn", "guide", 1920, 1080, 72, 252, 0x78451f9264db90fa),
    ("product-turn", "guide", 1920, 1080, 143, 252, 0x360e10752f433f92),
    ("product-turn", "clean", 1080, 1920, 0, 152, 0x993b1227acedb46f),
    ("product-turn", "clean", 1080, 1920, 72, 152, 0x61b6d7e8742f2596),
    ("product-turn", "clean", 1080, 1920, 143, 152, 0xdf7f29b9dddfe152),
    ("product-turn", "ids", 1920, 1080, 0, 252, 0x4556fe2f8cbba48c),
    ("product-turn", "ids", 1920, 1080, 72, 252, 0x6e49cac8b8e4ff85),
    ("product-turn", "ids", 1920, 1080, 143, 252, 0x828916e6df1ca68d),
    ("fog-reveal", "guide", 1920, 1080, 0, 488, 0xd085ac615ae21c3f),
    ("fog-reveal", "guide", 1920, 1080, 96, 488, 0x92f1dbb44f5f5680),
    ("fog-reveal", "guide", 1920, 1080, 191, 488, 0xa032b61047903d40),
    ("fog-reveal", "clean", 1080, 1920, 0, 240, 0x146db1005ff6390a),
    ("fog-reveal", "clean", 1080, 1920, 96, 240, 0xe9cd0e2c6ceea2d5),
    ("fog-reveal", "clean", 1080, 1920, 191, 240, 0x4523fc4f66f81d42),
    ("fog-reveal", "ids", 1920, 1080, 0, 488, 0x665fe254cdaeabac),
    ("fog-reveal", "ids", 1920, 1080, 96, 488, 0x906af63002485ba3),
    ("fog-reveal", "ids", 1920, 1080, 191, 488, 0x582d19311e24c7bb),
];

#[test]
fn frames_match_the_spikes_sampler_to_the_byte() {
    for &(name, pass, w, h, frame, count, hash) in GOLDEN {
        let guide = MotionGuide::parse(scene(name)).unwrap();
        let pass = GuidePass::from_code(pass).unwrap();
        let (c, tris) = guide.sample(frame, pass, w, h).unwrap();
        assert_eq!(tris.len(), count, "{name} {pass:?} frame {frame}");
        assert_eq!(frame_hash(&c, &tris), hash, "{name} {pass:?} frame {frame}");
    }
}

#[test]
fn layouts_match_the_engine() {
    assert_eq!(std::mem::size_of::<GuideTriangle>(), 44);
    assert_eq!(std::mem::size_of::<FrameConstants>(), 128);
}

#[test]
fn a_box_has_twelve_triangles_and_a_ball_of_ten_has_eighty() {
    assert_eq!(shape_counts(), (12, 80));
}

#[test]
fn every_scene_of_the_spike_and_every_model_trial_reads() {
    for name in [
        "starter",
        "alpine",
        "walk-door",
        "product-turn",
        "fog-reveal",
        "trial-kitchen",
        "trial-runner",
        "trial-drone",
        "trial-car",
        "trial-chess",
    ] {
        let guide = MotionGuide::parse(scene(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(guide.frames() > 0);
        let last = guide.frames() - 1;
        guide.sample(last, GuidePass::Guide, 1080, 1920).unwrap();
    }
}

#[test]
fn the_starter_has_the_reference_shots() {
    let guide = MotionGuide::parse(STARTER).unwrap();
    assert_eq!(guide.frames(), 96);
    assert_eq!(guide.fps(), 24);
    assert_eq!(guide.duration_ms(), 4000);
    assert_eq!(guide.shot_starts(), vec![0, 48]);
    assert_eq!(guide.shot_of(47), (0, 47));
    assert_eq!(guide.shot_of(48), (1, 0));
    let (c, tris) = guide.sample(0, GuidePass::Guide, 1920, 1080).unwrap();
    assert_eq!(c.low[3], 1920.0);
    let (_, clean) = guide.sample(0, GuidePass::Clean, 1920, 1080).unwrap();
    assert!(
        clean.len() < tris.len(),
        "the clean pass leaves the ball out"
    );
    assert!(guide.sample(96, GuidePass::Guide, 1920, 1080).is_err());
}

#[test]
fn keys_ease_between_frames() {
    let keys = [
        (0u32, GuideEase::Linear),
        (10, GuideEase::Smooth),
        (20, GuideEase::Hold),
        (30, GuideEase::Linear),
    ];
    let at = |k: &(u32, GuideEase)| k.0;
    let e = |k: &(u32, GuideEase)| k.1;
    assert_eq!(between(&keys, at, e, 5), (0, 1, 0.5));
    assert_eq!(between(&keys, at, e, 15), (1, 2, 0.5));
    assert_eq!(between(&keys, at, e, 25), (2, 3, 0.0));
    assert_eq!(between(&keys, at, e, 40), (3, 3, 0.0));
    let (_, _, t) = between(&keys, at, e, 12);
    assert!((t - 0.104).abs() < 1e-9);
}

#[test]
fn a_cycle_wraps_frames_past_its_first_key() {
    assert_eq!(key_frame(10, None, 57), 57);
    assert_eq!(key_frame(10, Some(12), 5), 5);
    assert_eq!(key_frame(10, Some(12), 10), 10);
    assert_eq!(key_frame(10, Some(12), 21), 21);
    assert_eq!(key_frame(10, Some(12), 22), 10);
    assert_eq!(key_frame(10, Some(12), 35), 11);
}

fn edited(edit: &dyn Fn(&mut serde_json::Value)) -> serde_json::Value {
    let mut j: serde_json::Value = serde_json::from_str(STARTER).unwrap();
    edit(&mut j);
    j
}

fn refusal(edit: &dyn Fn(&mut serde_json::Value)) -> String {
    MotionGuide::parse(&edited(edit).to_string())
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default()
}

#[test]
fn a_cycled_shape_repeats_its_keys() {
    // The ball bounces on a key per frame; keep its first 12 keys and
    // cycle them over the whole guide.
    let j = edited(&|j| {
        let ball = &mut j["shapes"][2];
        let keys = ball["keys"].as_array().unwrap()[..13].to_vec();
        ball["keys"] = keys.into();
        ball["cycle"] = 12.into();
    });
    let guide = MotionGuide::parse(&j.to_string()).unwrap();
    let ball_at = |f| {
        let (_, tris) = guide.sample(f, GuidePass::Ids, 640, 360).unwrap();
        tris.iter()
            .filter(|t| t.group == ShapeGroup::Lead.id())
            .map(|t| t.a)
            .collect::<Vec<_>>()
    };
    assert_eq!(ball_at(3), ball_at(15));
    assert_eq!(ball_at(3), ball_at(87));
    assert_ne!(ball_at(3), ball_at(4));
}

#[test]
fn mistakes_a_model_makes_are_named() {
    use serde_json::json;
    assert!(refusal(&|j| j["format"] = "x".into()).contains("format"));
    assert!(refusal(&|j| j["fps"] = 0.into()).contains("fps"));
    assert!(refusal(&|j| j["shots"][0]["camera"][0]["at"] = 999.into()).contains("past the shot"));
    assert!(refusal(&|j| j["shots"][0]["camera"][0]["lens"] = 4.into()).contains("lens"));
    assert!(refusal(&|j| j["shapes"][0]["color"] = "red".into()).contains("#rrggbb"));
    assert!(refusal(&|j| j["shapes"][0]["color"] = "#+12345".into()).contains("#rrggbb"));
    assert!(refusal(&|j| j["shapes"][0]["parent"] = "nobody".into()).contains("earlier shape"));
    assert!(refusal(&|j| j["shapes"][0]["wobble"] = 1.into()).contains("unknown field"));
    assert!(
        refusal(&|j| j["shapes"][0]["from"] = 3_000_000_000u64.into()).contains("past the guide")
    );
    assert!(
        refusal(&|j| j["shapes"][2]["keys"][95]["at"] = 3_000_000_000u64.into())
            .contains("past the guide")
    );
    assert!(
        refusal(&|j| j["shots"][0]["camera"][0]["target"] = json!([-2.8, 99.0, 7.0001]))
            .contains("straight up")
    );
    assert!(refusal(&|j| j["shapes"][0]["cycle"] = 1.into()).contains("cycle must be"));
    assert!(refusal(&|j| j["shapes"][2]["cycle"] = 12.into()).contains("a cycle of 12 frames"));
    assert!(
        refusal(&|j| j["shapes"][1]["name"] = j["shapes"][0]["name"].clone()).contains("unique")
    );
    assert!(refusal(&|j| j["shots"][0]["frames"] = 20_000.into()).contains("at most"));
    assert!(refusal(&|j| j["world"]["sun"] = json!([0, 0, 0])).contains("world.sun"));
    // Each refusal names where it is.
    assert!(
        refusal(&|j| j["shots"][1]["camera"][0]["lens"] = 400.into()).starts_with("shots[1] (")
    );
}

#[test]
fn a_guide_too_large_is_refused_before_it_is_read() {
    let big = " ".repeat(MAX_MOTION_GUIDE_BYTES + 1);
    assert_eq!(MotionGuide::parse(&big), Err(MotionGuideError::TooLarge));
}

#[test]
fn passes_have_codes_and_the_engines_layers() {
    for p in GuidePass::ALL {
        assert_eq!(GuidePass::from_code(p.code()), Some(p));
    }
    assert_eq!(GuidePass::from_code("beauty"), None);
    assert_eq!(GuidePass::Clean.layer(), GuidePass::Guide.layer());
    assert_eq!(GuidePass::Ids.layer(), 3);
}

#[test]
fn the_prompt_names_the_format_and_every_field_the_checks_read() {
    for word in [
        MOTION_GUIDE_FORMAT,
        "fps",
        "world",
        "shots",
        "camera",
        "lens",
        "roll",
        "ease",
        "shapes",
        "kind",
        "group",
        "color",
        "keys",
        "rotation",
        "size",
        "parent",
        "repeat",
        "from",
        "until",
        "detail",
        "taper",
        "unlit",
        "cycle",
        "shadows",
        "fog",
    ] {
        assert!(MOTION_GUIDE_PROMPT.contains(word), "{word}");
    }
}

#[test]
fn a_camera_that_passes_straight_overhead_between_keys_is_refused() {
    use serde_json::json;
    // Both keys look sideways, but halfway the camera stands right over its
    // target.
    let text = refusal(&|j| {
        j["shots"][0]["camera"] = json!([
            { "at": 0, "position": [-4.0, 5.0, 0.0], "target": [0.0, 0.0, 0.0], "lens": 35 },
            { "at": 47, "position": [4.0, 5.0, 0.0], "target": [0.0, 0.0, 0.0], "lens": 35 }
        ]);
    });
    assert!(text.contains("between its camera keys"), "{text}");
}

#[test]
fn a_guide_that_could_draw_too_many_triangles_is_refused_before_drawing() {
    use serde_json::json;
    let text = refusal(&|j| {
        let shapes = j["shapes"].as_array_mut().unwrap();
        for i in 0..20 {
            shapes.push(json!({
                "name": format!("crowd{i}"), "kind": "ball", "group": "crowd",
                "color": "#808080", "detail": 32,
                "keys": [{ "at": 0, "position": [0, 0, 0], "size": [1, 1, 1] }],
                "repeat": { "count": 500, "offset": [1, 0, 0] }
            }));
        }
    });
    assert!(text.contains("more than 4000000 triangles"), "{text}");
}

#[test]
fn the_bound_on_triangles_holds_for_every_scene() {
    for name in [
        "starter",
        "alpine",
        "walk-door",
        "product-turn",
        "fog-reveal",
        "trial-chess",
    ] {
        let guide = MotionGuide::parse(scene(name)).unwrap();
        let bound: usize = guide
            .scene()
            .shapes
            .iter()
            .map(|s| {
                super::sample::triangles_of(s.kind, s.detail)
                    * s.repeat.as_ref().map_or(1, |r| r.count as usize)
            })
            .sum();
        for f in [0, guide.frames() / 2, guide.frames() - 1] {
            let (_, tris) = guide.sample(f, GuidePass::Guide, 640, 360).unwrap();
            assert!(tris.len() <= bound, "{name} frame {f}");
        }
    }
}

#[test]
fn a_checked_guide_reads_back_from_the_json_it_writes() {
    // The C++ engine is handed the checked guide as a file (#623): what
    // Bardo writes must read back as the same guide, to the bit.
    for name in [
        "starter",
        "alpine",
        "walk-door",
        "product-turn",
        "fog-reveal",
        "trial-runner",
    ] {
        let guide = MotionGuide::parse(scene(name)).unwrap();
        let written = guide.to_json();
        assert_eq!(MotionGuide::parse(&written).unwrap(), guide, "{name}");
    }
    let cycled = edited(&|j| {
        let ball = &mut j["shapes"][2];
        let keys = ball["keys"].as_array().unwrap()[..13].to_vec();
        ball["keys"] = keys.into();
        ball["cycle"] = 12.into();
    });
    let guide = MotionGuide::parse(&cycled.to_string()).unwrap();
    assert!(guide.to_json().contains("\"cycle\":12"));
    assert_eq!(MotionGuide::parse(&guide.to_json()).unwrap(), guide);
}

#[test]
fn renderers_have_stable_codes() {
    for renderer in GuideRendererId::ALL {
        assert_eq!(GuideRendererId::from_code(renderer.code()), Some(renderer));
    }
    assert_eq!(GuideRendererId::Rust.code(), "rust");
    assert_eq!(GuideRendererId::Cpp.code(), "cpp");
    assert_eq!(GuideRendererId::from_code("blender"), None);
}
