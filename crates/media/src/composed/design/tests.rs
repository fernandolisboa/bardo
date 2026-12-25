use std::time::Duration;

use bardo_domain::{
    Composition, ContentLanguage, Corners, Decimal, Design, Entrance, FrameShape, Graphics,
    LineWeight, Rgb, STARTING_GRAPHICS, SceneWord, SceneWords, TypePair,
    composition_limits as limits, drawable_set, entrances,
};
use serde_json::json;

use super::super::display::{Area, Op};
use super::super::raster::Renderer;
use super::super::text::{Face, Shaper};
use super::*;

#[path = "figure_tests.rs"]
mod figure_tests;
use figure_tests::character_layout;

const SHAPES: [FrameShape; 2] = [FrameShape::Vertical, FrameShape::Landscape];
const LANGUAGES: [ContentLanguage; 2] = [ContentLanguage::Portuguese, ContentLanguage::English];

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

/// A scene's words, one every 300 ms from 120 ms, so cues fall between
/// frames.
fn words(count: usize) -> SceneWords {
    SceneWords::new(
        (0..count)
            .map(|index| SceneWord {
                word: format!("w{index}"),
                start: ms(120 + 300 * index as u64 + if index % 3 == 1 { 37 } else { 0 }),
            })
            .collect(),
    )
}

fn cue(at: usize) -> serde_json::Value {
    json!({ "at": at, "word": format!("w{at}") })
}

/// One sample of each design, in `language`, with the accents and signs
/// its channels write.
fn sample(design: Design, language: ContentLanguage) -> Composition {
    let pt = language == ContentLanguage::Portuguese;
    let value = match design {
        Design::Title => json!({
            "format": 1, "design": "title",
            "title": if pt { "Capítulo 2: a viagem às estrelas" } else { "Chapter 2: the journey out" },
            "subtitle": if pt { "Como duas sondas saíram do Sistema Solar" } else { "How two probes left the Solar System" },
            "subtitle_cue": cue(3),
        }),
        Design::KeyNumber => json!({
            "format": 1, "design": "key_number",
            "title": if pt { "Distância da Voyager 1" } else { "How far Voyager 1 is" },
            "value": "24.9", "unit": if pt { "bilhões de km" } else { "billion km" },
            "caption": if pt { "Mais longe que qualquer objeto feito à mão" } else { "Farther than anything made by hand" },
            "cue": cue(2), "footnote": if pt { "Em dezembro de 2026 · NASA" } else { "As of December 2026 · NASA" },
        }),
        Design::Comparison => json!({
            "format": 1, "design": "comparison",
            "title": if pt { "Até onde as sondas já chegaram" } else { "How far the probes have travelled" },
            "unit": if pt { "bilhões de km" } else { "billion km" },
            "items": [
                { "label": "Voyager 1", "value": "24.9", "cue": cue(2) },
                { "label": "Voyager 2", "value": "20.8", "cue": cue(5) },
                { "label": "Pioneer 10", "value": "20.4", "cue": cue(8) },
                { "label": if pt { "New Horizons — Plutão" } else { "New Horizons — Pluto" }, "value": "9.4", "cue": cue(10) },
            ],
            "footnote": if pt { "Distâncias aproximadas" } else { "Approximate distances" },
        }),
        Design::RankedList => json!({
            "format": 1, "design": "ranked_list",
            "title": if pt { "Os planetas mais quentes" } else { "The hottest planets" },
            "items": [
                { "text": if pt { "Vênus: 464 °C na superfície" } else { "Venus: 464 °C at the surface" }, "cue": cue(2) },
                { "text": if pt { "Mercúrio, de dia" } else { "Mercury, by day" }, "cue": cue(4) },
                { "text": if pt { "Terra" } else { "Earth" }, "cue": cue(6) },
                { "text": "Marte", "cue": cue(8) },
            ],
            "descending": true,
        }),
        Design::Timeline => json!({
            "format": 1, "design": "timeline",
            "title": if pt { "A viagem das Voyager" } else { "The Voyagers' journey" },
            "items": [
                { "when": "1977", "text": if pt { "Lançamento" } else { "Launch" }, "cue": cue(1) },
                { "when": "1979", "text": if pt { "Júpiter" } else { "Jupiter" }, "cue": cue(3) },
                { "when": "1981", "text": "Saturno", "cue": cue(5) },
                { "when": "1989", "text": if pt { "Netuno" } else { "Neptune" }, "cue": cue(7) },
                { "when": "2012", "text": if pt { "Espaço interestelar" } else { "Interstellar space" }, "cue": cue(9) },
            ],
            "footnote": if pt { "Missão em operação" } else { "Mission still running" },
        }),
        Design::Quote => json!({
            "format": 1, "design": "quote",
            "text": if pt { "Olhe de novo para esse ponto. É aqui. É a nossa casa. Somos nós." } else { "Look again at that dot. That's here. That's home. That's us." },
            "by": "Carl Sagan", "role": if pt { "astrônomo, em 1994" } else { "astronomer, in 1994" },
            "cue": cue(1), "by_cue": cue(7),
        }),
        Design::Character => return character(language, false),
    };
    Composition::from_value(&value).expect("a sample composition")
}

const SHEET: &str = "5a1c0c0e-7b2f-4a55-9a5e-0f6d2f0a7c11";
const BACKDROP: &str = "0b8f6a52-3c1e-4d7a-9f20-5e6b1c2d3a41";

/// A character explaining something: two poses, a title and two lines.
fn character(language: ContentLanguage, backdrop: bool) -> Composition {
    let pt = language == ContentLanguage::Portuguese;
    let mut value = json!({
        "format": 2, "design": "character", "sheet": SHEET,
        "poses": [{ "pose": "rest" }, { "pose": "explain", "cue": cue(5) }],
        "title": if pt { "Por que o sinal enfraquece" } else { "Why the signal fades" },
        "lines": [
            { "text": if pt { "Distância" } else { "Distance" }, "cue": cue(3) },
            { "text": if pt { "24,9 bilhões de km até a Voyager 1" } else { "24.9 billion km to Voyager 1" }, "cue": cue(8) },
        ],
        "footnote": if pt { "Em dezembro de 2026 · NASA" } else { "As of December 2026 · NASA" },
    });
    if backdrop {
        value["backdrop"] = json!(BACKDROP);
    }
    Composition::from_value(&value).expect("a character's scene")
}

const LENGTH: Duration = Duration::from_millis(4_000);

fn graphics() -> Graphics {
    STARTING_GRAPHICS[0].graphics
}

fn layout_in(
    composition: &Composition,
    graphics: &Graphics,
    language: ContentLanguage,
    shape: FrameShape,
) -> Layout {
    let timing = entrances(&composition.elements(), &words(14), LENGTH);
    let mut shaper = Shaper::new(graphics.type_pair).unwrap();
    Layout::new(
        &ComposedScene {
            composition,
            graphics,
            language,
            shape,
            entrances: &timing,
        },
        &mut shaper,
    )
}

fn layout(design: Design, language: ContentLanguage, shape: FrameShape) -> Layout {
    layout_in(&sample(design, language), &graphics(), language, shape)
}

fn texts(ops: &[Op]) -> Vec<&str> {
    ops.iter()
        .filter_map(|op| match op {
            Op::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_composed_room_is_the_card_room_above_the_caption_band() {
    let tall = composed_room(FrameShape::Vertical);
    assert_eq!(
        tall,
        Area {
            x: 76.0,
            y: 173.0,
            width: 842.0,
            height: 1190.0 - 173.0,
        }
    );
    for shape in FrameShape::ALL {
        let room = composed_room(shape);
        let (_, height) = shape.size();
        assert!(
            room.bottom() <= height as f32 * (1.0 - bardo_domain::caption_band(shape) as f32) + 0.5
        );
        assert!(room.height > 300.0, "{shape:?} {room:?}");
    }
}

#[test]
fn a_bar_enters_on_its_word_and_counts_to_its_value_as_written() {
    let layout = layout(
        Design::Comparison,
        ContentLanguage::Portuguese,
        FrameShape::Vertical,
    );
    // Bar 2's cue is word 5, at 1,620 ms.
    let before = layout.frame(ms(1_619));
    let after = layout.frame(ms(1_620 + 34));
    assert!(!texts(&before).contains(&"Voyager 2"));
    assert!(texts(&after).contains(&"Voyager 2"));
    // Its number counts up: not yet its value.
    assert!(!texts(&after).contains(&"20,8"), "{:?}", texts(&after));
    assert!(texts(&after).contains(&"2,5"), "{:?}", texts(&after));
    let settled = layout.frame(ms(3_900));
    for written in ["24,9", "20,8", "20,4", "9,4"] {
        assert!(texts(&settled).contains(&written), "{written}");
    }
    let english = super::Layout::frame(
        &self::layout(
            Design::Comparison,
            ContentLanguage::English,
            FrameShape::Vertical,
        ),
        ms(3_900),
    );
    assert!(texts(&english).contains(&"24.9"));
}

#[test]
fn an_element_starts_entering_within_one_frame_of_its_word() {
    for design in Design::ALL {
        for shape in SHAPES {
            let layout = layout(design, ContentLanguage::English, shape);
            for entrance in &layout.entrances {
                let Entrance::At { time, .. } = entrance else {
                    continue;
                };
                // The first frame at or after the word shows more than the
                // frame before it.
                let index = (time.as_secs_f64() * 30.0).ceil() as usize;
                let after = layout.frame(super::super::clip::frame_time(index + 1));
                let before = layout.frame(super::super::clip::frame_time(index.saturating_sub(1)));
                assert_ne!(after, before, "{design:?} {shape:?} {time:?}");
            }
        }
    }
}

#[test]
fn a_number_counts_from_zero_with_its_decimals_and_never_rounds() {
    let value = Decimal::parse("24.9").unwrap();
    assert_eq!(counted(&value, 0.0).as_str(), "0.0");
    assert_eq!(counted(&value, 0.5).as_str(), "12.4");
    assert_eq!(counted(&value, 1.0).as_str(), "24.9");
    let big = Decimal::parse("123456789012.345").unwrap();
    assert_eq!(counted(&big, 1.0).as_str(), "123456789012.345");
    assert_eq!(
        counted(&big, 0.999_999_999).as_str().len(),
        "123456789012.345".len()
    );
    let whole = Decimal::parse("1977").unwrap();
    assert_eq!(counted(&whole, 0.25).as_str(), "494");
}

#[test]
fn a_key_number_that_does_not_count_shows_its_value_from_its_entrance() {
    let mut value = serde_json::to_value(json!({
        "format": 1, "design": "key_number", "value": "1977", "grouping": false,
        "count": false, "cue": cue(2),
    }))
    .unwrap();
    let composition = Composition::from_value(&value).unwrap();
    let layout = layout_in(
        &composition,
        &graphics(),
        ContentLanguage::Portuguese,
        FrameShape::Vertical,
    );
    assert!(texts(&layout.frame(ms(800))).contains(&"1977"));
    value["count"] = json!(true);
    value["grouping"] = json!(true);
    value["value"] = json!("24900");
    let composition = Composition::from_value(&value).unwrap();
    let layout = layout_in(
        &composition,
        &graphics(),
        ContentLanguage::Portuguese,
        FrameShape::Vertical,
    );
    assert!(texts(&layout.frame(ms(3_000))).contains(&"24.900"));
}

#[test]
fn a_scene_too_short_to_move_shows_every_element_settled() {
    let composition = sample(Design::Comparison, ContentLanguage::English);
    let length = ms(700);
    let timing = entrances(&composition.elements(), &words(14), length);
    assert!(timing.iter().all(|entrance| *entrance == Entrance::Settled));
    let graphics = graphics();
    let mut shaper = Shaper::new(graphics.type_pair).unwrap();
    let layout = Layout::new(
        &ComposedScene {
            composition: &composition,
            graphics: &graphics,
            language: ContentLanguage::English,
            shape: FrameShape::Landscape,
            entrances: &timing,
        },
        &mut shaper,
    );
    assert_eq!(layout.frame(Duration::ZERO), layout.frame(ms(800)));
    assert!(texts(&layout.frame(Duration::ZERO)).contains(&"24.9"));
}

#[test]
fn a_ranked_list_counts_down_when_descending_and_shows_dots_when_unnumbered() {
    let layout = layout(
        Design::RankedList,
        ContentLanguage::English,
        FrameShape::Vertical,
    );
    let frame = layout.frame(ms(3_900));
    let ranks: Vec<&str> = texts(&frame)
        .into_iter()
        .filter(|text| text.len() == 1)
        .collect();
    assert_eq!(ranks, ["4", "3", "2", "1"]);
    let composition = Composition::from_value(&json!({
        "format": 1, "design": "ranked_list", "numbered": false,
        "items": [{ "text": "One" }, { "text": "Two" }],
    }))
    .unwrap();
    let layout = layout_in(
        &composition,
        &graphics(),
        ContentLanguage::English,
        FrameShape::Landscape,
    );
    let dots = layout
        .frame(ms(3_900))
        .iter()
        .filter(|op| matches!(op, Op::Circle { .. }))
        .count();
    assert_eq!(dots, 2);
}

/// The forms' sample answers every field: another colour, type pair,
/// corner or weight changes what it draws, and it fits in every pair.
#[test]
fn a_sample_shows_every_field_of_the_graphics() {
    let value = json!({
        "format": 1,
        "design": "comparison",
        "items": [
            {"label": "Emperor penguin", "value": "562.5"},
            {"label": "Sea lion", "value": "274.5"},
        ],
    });
    let bars = Composition::from_value(&value).unwrap();
    for shape in [FrameShape::Vertical, FrameShape::Landscape] {
        let ops = |graphics: &Graphics| {
            let mut shaper = Shaper::new(graphics.type_pair).unwrap();
            let layout = Layout::sample(
                &ComposedScene {
                    composition: &bars,
                    graphics,
                    language: ContentLanguage::English,
                    shape,
                    entrances: &[],
                },
                "How deep they go",
                "Sample figures, in metres",
                &mut shaper,
            );
            assert!(layout.fits(), "{:?}", layout.misfits());
            layout.frame(Duration::ZERO)
        };
        let start = graphics();
        let base = ops(&start);
        let other = Rgb(0x12, 0x34, 0x56);
        let mut changed: Vec<Graphics> = Vec::new();
        for field in 0..5 {
            let mut one = start;
            match field {
                0 => one.colours.ground = other,
                1 => one.colours.ground_end = Some(other),
                2 => one.colours.ink = other,
                3 => one.colours.accent = other,
                _ => one.colours.muted = other,
            }
            changed.push(one);
        }
        let pairs = TypePair::ALL.into_iter().filter(|p| *p != start.type_pair);
        changed.extend(pairs.map(|type_pair| Graphics { type_pair, ..start }));
        let corners = Corners::ALL.into_iter().filter(|c| *c != start.corners);
        changed.extend(corners.map(|corners| Graphics { corners, ..start }));
        let weights = LineWeight::ALL.into_iter().filter(|w| *w != start.weight);
        changed.extend(weights.map(|weight| Graphics { weight, ..start }));
        for one in changed {
            assert_ne!(ops(&one), base, "{shape:?} {one:?}");
        }
    }
}

#[test]
fn a_timeline_line_reaches_each_event_as_it_enters() {
    let layout = layout(
        Design::Timeline,
        ContentLanguage::English,
        FrameShape::Landscape,
    );
    let reach = |t: u64| {
        layout
            .frame(ms(t))
            .iter()
            .filter_map(|op| match op {
                Op::Rect { area, colour, .. } if colour.3 == 255 => Some(area.width),
                _ => None,
            })
            .fold(0.0_f32, f32::max)
    };
    // Event 2 (word 3, at 1,057 ms) has come in by 1,600 ms; event 3
    // (word 5) not yet.
    assert!(reach(600) < reach(1_600));
    assert!(reach(1_600) < reach(3_900));
}

/// The texts of `design` at every limit, in the widest letters of each
/// face, in words of seven.
fn longest(design: Design, wide: char) -> Composition {
    let text = |count: usize| -> String {
        (0..count)
            .map(|index| if index % 8 == 7 { ' ' } else { wide })
            .collect::<String>()
            .trim_end()
            .to_owned()
    };
    let value = "999999999999.999";
    let item = |index: usize| cue(index);
    let json = match design {
        Design::Title => json!({
            "format": 1, "design": "title", "title": text(limits::TITLE),
            "subtitle": text(limits::SUBTITLE), "footnote": text(limits::FOOTNOTE),
        }),
        Design::KeyNumber => json!({
            "format": 1, "design": "key_number", "title": text(limits::TITLE),
            "value": value, "prefix": text(limits::PREFIX), "unit": text(limits::KEY_UNIT),
            "caption": text(limits::CAPTION), "footnote": text(limits::FOOTNOTE),
        }),
        Design::Comparison => json!({
            "format": 1, "design": "comparison", "title": text(limits::TITLE),
            "unit": text(limits::COMPARISON_UNIT), "footnote": text(limits::FOOTNOTE),
            "items": (0..limits::BARS.1).map(|index| json!({
                "label": text(limits::LABEL), "value": value, "cue": item(index),
            })).collect::<Vec<_>>(),
        }),
        Design::RankedList => json!({
            "format": 1, "design": "ranked_list", "title": text(limits::TITLE),
            "footnote": text(limits::FOOTNOTE),
            "items": (0..limits::LINES.1).map(|_| json!({ "text": text(limits::LINE) })).collect::<Vec<_>>(),
        }),
        Design::Timeline => json!({
            "format": 1, "design": "timeline", "title": text(limits::TITLE),
            "footnote": text(limits::FOOTNOTE),
            "items": (0..limits::EVENTS.1).map(|_| json!({
                "when": text(limits::WHEN), "text": text(limits::EVENT),
            })).collect::<Vec<_>>(),
        }),
        Design::Quote => json!({
            "format": 1, "design": "quote", "text": text(limits::QUOTATION),
            "by": text(limits::BY), "role": text(limits::ROLE), "footnote": text(limits::FOOTNOTE),
        }),
        Design::Character => json!({
            "format": 2, "design": "character", "sheet": SHEET, "poses": [{ "pose": "rest" }],
            "backdrop": BACKDROP,
            "title": text(limits::TITLE), "footnote": text(limits::FOOTNOTE),
            "lines": (0..limits::CHARACTER_LINES.1).map(|_| json!({ "text": text(limits::LINE) })).collect::<Vec<_>>(),
        }),
    };
    Composition::from_value(&json).expect("the longest composition")
}

/// The widest letter of the drawable set in `face`.
fn widest(shaper: &mut Shaper, face: Face) -> char {
    drawable_set()
        .filter(|c| c.is_alphabetic())
        .max_by(|a, b| {
            let a = shaper.width(face, 100.0, &a.to_string());
            let b = shaper.width(face, 100.0, &b.to_string());
            a.total_cmp(&b)
        })
        .unwrap()
}

#[test]
fn the_longest_text_of_every_field_fits_at_its_floor_in_every_shape() {
    let mut failures = Vec::new();
    for pair in bardo_domain::TypePair::ALL {
        let mut shaper = Shaper::new(pair).unwrap();
        let letters = [
            widest(&mut shaper, Face::Display),
            widest(&mut shaper, Face::Text),
        ];
        let graphics = Graphics {
            type_pair: pair,
            ..graphics()
        };
        for design in Design::ALL {
            for letter in letters {
                let composition = longest(design, letter);
                for shape in FrameShape::ALL {
                    let layout =
                        layout_in(&composition, &graphics, ContentLanguage::Portuguese, shape);
                    if !layout.fits() {
                        failures.push(format!(
                            "{pair:?} {design:?} {shape:?} '{letter}': {:?}",
                            layout.misfits()
                        ));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn every_type_pair_draws_the_whole_drawable_set() {
    for pair in bardo_domain::TypePair::ALL {
        let mut shaper = Shaper::new(pair).unwrap();
        for face in Face::ALL {
            for c in drawable_set().filter(|c| !c.is_whitespace()) {
                assert!(
                    shaper.shape(face, &c.to_string()).complete(),
                    "{pair:?} {face:?} {c:?}"
                );
            }
        }
    }
}

/// The frame's pixels outside `room`.
fn outside(frame: &[u8], (width, _): (u32, u32), room: Area) -> Vec<u8> {
    frame
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(index, _)| {
            let (x, y) = (
                (index % width as usize) as f32,
                (index / width as usize) as f32,
            );
            !(x >= room.x.floor()
                && x < room.right().ceil()
                && y >= room.y.floor()
                && y < room.bottom().ceil())
        })
        .flat_map(|(_, pixel)| pixel.to_vec())
        .collect()
}

#[test]
fn nothing_is_drawn_outside_the_room() {
    let pairs = bardo_domain::TypePair::ALL;
    for (pair, design) in pairs
        .into_iter()
        .flat_map(|pair| Design::ALL.map(|design| (pair, design)))
    {
        let graphics = Graphics {
            type_pair: pair,
            ..graphics()
        };
        let mut shaper = Shaper::new(pair).unwrap();
        let wide = widest(&mut shaper, Face::Text);
        for composition in [
            sample(design, ContentLanguage::English),
            longest(design, wide),
        ] {
            for shape in FrameShape::ALL {
                let layout = layout_in(&composition, &graphics, ContentLanguage::English, shape);
                let mut renderer =
                    Renderer::new(layout.size(), layout.room(), layout.type_pair()).unwrap();
                let ground = renderer.draw(&layout.frame(Duration::ZERO)[..1]).to_vec();
                let drawn = renderer.draw(&layout.frame(ms(3_900))).to_vec();
                assert!(
                    outside(&ground, layout.size(), layout.room())
                        == outside(&drawn, layout.size(), layout.room()),
                    "{pair:?} {design:?} {shape:?}"
                );
            }
        }
    }
}

/// A frame's fingerprint: its bytes, hashed (FNV-1a, 64 bits).
fn fingerprint(frame: &[u8]) -> String {
    let hash = frame.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

const GOLDEN: &str = include_str!("golden.txt");

/// Every design in 9:16 and 16:9, pt-BR and en-US, settled and as an
/// element enters, against stored fingerprints of their pixels: drawing
/// does not depend on the machine, so Linux and Windows draw the same
/// bytes. `BARDO_BLESS=1` writes the fingerprints anew, and
/// `BARDO_GOLDEN_PNG=<folder>` writes the frames there to look at.
#[test]
fn golden_frames_match_byte_for_byte() {
    let pictures = std::env::var_os("BARDO_GOLDEN_PNG").map(std::path::PathBuf::from);
    let mut lines = Vec::new();
    let mut draw = |name: String, layout: &Layout, at: Duration| {
        let mut renderer = Renderer::of(layout).unwrap();
        let frame = renderer.draw(&layout.frame(at)).to_vec();
        if let Some(folder) = &pictures {
            std::fs::create_dir_all(folder).unwrap();
            let (width, height) = layout.size();
            image::RgbaImage::from_raw(width, height, frame.clone())
                .unwrap()
                .save(folder.join(format!("{name}.png")))
                .unwrap();
        }
        lines.push(format!("{name} {}", fingerprint(&frame)));
    };
    let named = |design: Design, shape: FrameShape, language: ContentLanguage| {
        format!(
            "{}-{}-{}",
            design.code(),
            shape.code().replace(':', "x"),
            language.code()
        )
    };
    for design in Design::PLAIN {
        for shape in SHAPES {
            for language in LANGUAGES {
                let layout = layout(design, language, shape);
                for (moment, at) in [("entering", ms(1_850)), ("settled", ms(3_900))] {
                    let name = format!("{}-{moment}", named(design, shape, language));
                    draw(name, &layout, at);
                }
            }
        }
    }
    // Every other starting graphics once, settled: its type pair, corners
    // and weight with it (#504).
    for start in &STARTING_GRAPHICS[1..] {
        for design in Design::PLAIN {
            let (language, shape) = (ContentLanguage::Portuguese, FrameShape::Vertical);
            let layout = layout_in(&sample(design, language), &start.graphics, language, shape);
            let name = format!("{}-{}", named(design, shape, language), start.code);
            draw(name, &layout, ms(3_900));
        }
    }
    // A character in the four shapes: at rest with its mouth closed, then
    // on its second pose with the mouth open.
    for shape in FrameShape::ALL {
        for backdrop in [false, true] {
            let layout = character_layout(shape, backdrop, &graphics());
            for (moment, at) in [("rest", ms(600)), ("speaking", ms(3_900))] {
                let behind = if backdrop { "place" } else { "ground" };
                let name = format!(
                    "character-{}-{behind}-{moment}",
                    shape.code().replace(':', "x")
                );
                draw(name, &layout, at);
            }
        }
    }
    let made = lines.join("\n") + "\n";
    if std::env::var_os("BARDO_BLESS").is_some() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/composed/design/golden.txt");
        std::fs::write(path, &made).unwrap();
        return;
    }
    let stored: Vec<&str> = GOLDEN.lines().collect();
    let made: Vec<&str> = made.lines().collect();
    assert_eq!(stored.len(), made.len(), "frames stored and drawn");
    for (stored, made) in stored.iter().zip(&made) {
        assert_eq!(stored, made);
    }
}

/// The box each settled text takes: left, right, top and bottom.
fn text_boxes(
    ops: &[Op],
    shaper: &mut Shaper,
    pair: bardo_domain::TypePair,
) -> Vec<(f32, f32, f32, f32, String)> {
    ops.iter()
        .filter_map(|op| match op {
            Op::Text {
                face,
                size,
                x,
                y,
                anchor,
                text,
                ..
            } => {
                let width = shaper.width(*face, *size, text);
                let left = match anchor {
                    Anchor::Left => *x,
                    Anchor::Centre => x - width / 2.0,
                    Anchor::Right => x - width,
                };
                let top = y - size * face.ascent(pair);
                Some((left, left + width, top, *y, text.clone()))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn no_two_texts_of_a_settled_frame_overlap() {
    let mut failures = Vec::new();
    let pairs = bardo_domain::TypePair::ALL;
    for (pair, design) in pairs
        .into_iter()
        .flat_map(|pair| Design::ALL.map(|design| (pair, design)))
    {
        let graphics = Graphics {
            type_pair: pair,
            ..graphics()
        };
        let mut shaper = Shaper::new(pair).unwrap();
        let letter = widest(&mut shaper, Face::Text);
        for composition in [
            sample(design, ContentLanguage::English),
            longest(design, letter),
        ] {
            for shape in FrameShape::ALL {
                let layout = layout_in(&composition, &graphics, ContentLanguage::English, shape);
                let boxes = text_boxes(&layout.frame(LENGTH), &mut shaper, pair);
                for (index, a) in boxes.iter().enumerate() {
                    for b in &boxes[index + 1..] {
                        let across = a.0 < b.1 - 0.5 && b.0 < a.1 - 0.5;
                        let down = a.2 < b.3 - 0.5 && b.2 < a.3 - 0.5;
                        if across && down && a.4 != "\u{201c}" && b.4 != "\u{201c}" {
                            failures.push(format!("{pair:?} {design:?} {shape:?}: {a:?} / {b:?}"));
                        }
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
