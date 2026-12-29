//! `check-shots <folder>`: what the look job can tell from the screenshots
//! of a showcase walk (`bardo --showcase`, issue #166) without a person.
//! Each `<shot>.png` is read beside the `<shot>.json` Bardo wrote for it.
//!
//! - Drawn: the screenshot is not one flat colour (a blank or black
//!   window).
//! - Sized: it is as large as the shot asked the window to be.
//! - In its theme: its most common colour is one of the theme's grounds,
//!   so the theme was applied to the whole window.
//! - Its own place: no two places of one interface style, theme, language
//!   and size look the same, so each navigation went somewhere. The scenes
//!   in a chosen view are a place of their own (`projects-scenes-table`),
//!   so a view that changed nothing is caught too.
//! - In its accent: the shots that pick an accent (`overview-accent-teal`)
//!   are compared among themselves, so each accent changed the screen.
//! - In its language: Portuguese and English shots of a place differ.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context as _, bail};
use serde_json::{Value, json};

/// A colour within this distance on every channel counts as the same: a
/// software rasterizer may round a blended edge differently.
const TOLERANCE: i32 = 3;
/// Fewer distinct colours than this on a sample of the pixels is a blank
/// window.
const FEWEST_COLOURS: usize = 8;

struct Shot {
    name: String,
    style: String,
    theme: String,
    language: String,
    place: String,
    /// Whether the shot picks its accent (`overview-accent-teal`, #405),
    /// rather than leave it to the interface style.
    picks_accent: bool,
    width: u32,
    height: u32,
    /// The window's width as the interface measures it, in px at 100%
    /// interface size (#408): the width itself at 100%.
    measure: u32,
    /// The interface size the window should show and the one it drew,
    /// as percentages.
    interface_shown: String,
    interface_seen: String,
    grounds: Vec<[u8; 3]>,
    /// The width the navigation takes, and the one its interface style
    /// gives it in a window this wide.
    navigation: u32,
    navigation_style: u32,
    /// The header and a video's stage strip: the height each takes and
    /// the height of one line of it (issue #399).
    header: Option<Bar>,
    strip: Option<Bar>,
    /// Where the collection starts once no notice is over it: under the
    /// last of the screen's bars.
    start: Option<u32>,
    /// The height of the attention line, one of those bars, and of what
    /// stands over the collection under them (#899).
    attention: u32,
    /// The most it may be at this shot's density.
    attention_at_most: u32,
    notices: u32,
    /// The width the header's title was given and the one it needs.
    header_title: Option<(u32, u32)>,
    /// How short the shot's interface style lets the title be cut in
    /// this window.
    title_at_least: u32,
    /// A toolbar cut its end, so its leading action did not show whole
    /// (#637).
    toolbar_cut: bool,
    /// A figure's value did not show whole in its card at any size
    /// (#641).
    figure_held: bool,
}

/// A bar as a shot saw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Bar {
    height: u32,
    line: u32,
}

impl Bar {
    fn read(value: &Value) -> Option<Bar> {
        Some(Bar {
            height: u32::try_from(value.get("height")?.as_u64()?).ok()?,
            line: u32::try_from(value.get("line")?.as_u64()?).ok()?,
        })
    }

    /// Taller than its line (by more than a hairline): it wrapped.
    fn wrapped(self) -> bool {
        self.height > self.line + 2
    }
}

/// The narrowest window (by its measure, in px at 100% interface size)
/// the scenes' collection is held to its start in, and
/// how far from the window's top it may start (issue #399), the height of
/// the attention line aside, which has a most of its own (#899): whatever
/// a video warns of takes one line.
const SCENES_WINDOW: u32 = 1000;
const SCENES_START_AT_MOST: u32 = 180;
const ATTENTION_AT_MOST: u32 = 40;
/// The same at the spacious density, whose buttons reach 44 px.
const ATTENTION_AT_MOST_SPACIOUS: u32 = 46;
/// The shortest a header's title may be cut to
/// (`bardo_app::TITLE_AT_LEAST`), where a shot does not say (it is more
/// in a style of larger titles).
const TITLE_AT_LEAST: u32 = 160;

impl Shot {
    fn read(json: &Path) -> anyhow::Result<Shot> {
        let value: Value = serde_json::from_slice(&std::fs::read(json)?)?;
        let text = |key: &str| -> anyhow::Result<String> {
            Ok(value[key]
                .as_str()
                .with_context(|| format!("{} has no {key}", json.display()))?
                .to_owned())
        };
        let number = |key: &str| -> anyhow::Result<u32> {
            Ok(u32::try_from(value[key].as_u64().unwrap_or_default())?)
        };
        let grounds = value["grounds"]
            .as_array()
            .context("no grounds")?
            .iter()
            .filter_map(Value::as_str)
            .filter_map(parse_hex)
            .collect();
        Ok(Shot {
            name: text("name")?,
            style: text("style")?,
            theme: text("theme")?,
            language: text("language")?,
            place: text("place")?,
            picks_accent: value["accent"]
                .as_str()
                .is_some_and(|accent| accent != "auto"),
            width: number("width")?,
            height: number("height")?,
            measure: number("measure")?,
            interface_shown: text("interface_shown")?,
            interface_seen: text("interface_seen")?,
            grounds,
            navigation: number("navigation")?,
            navigation_style: number("navigation_style")?,
            header: Bar::read(&value["header"]),
            strip: Bar::read(&value["strip"]),
            start: value["start"]
                .as_u64()
                .and_then(|top| u32::try_from(top).ok()),
            attention: number("attention")?,
            attention_at_most: match value["density"].as_str() {
                Some("spacious") => ATTENTION_AT_MOST_SPACIOUS,
                _ => ATTENTION_AT_MOST,
            },
            notices: number("notices")?,
            header_title: (|| {
                let title = value.get("header_title")?;
                Some((
                    u32::try_from(title.get("shown")?.as_u64()?).ok()?,
                    u32::try_from(title.get("needs")?.as_u64()?).ok()?,
                ))
            })(),
            title_at_least: value["header_title"]["at_least"]
                .as_u64()
                .and_then(|floor| u32::try_from(floor).ok())
                .unwrap_or(TITLE_AT_LEAST),
            toolbar_cut: value["toolbar_cut"].as_bool().unwrap_or_default(),
            figure_held: value["figure_held"].as_bool().unwrap_or_default(),
        })
    }

    /// The bars of this shot that take more lines than they may: one, and
    /// two for the header of a place with controls of its own, which go
    /// under a title they would cut (#940).
    fn wrapped(&self) -> Vec<&'static str> {
        let own_controls = ["world", "styles"]
            .iter()
            .any(|place| self.place.starts_with(place));
        let header = self.header.map(|bar| Bar {
            line: bar.line * if own_controls { 2 } else { 1 },
            ..bar
        });
        [("header", header), ("strip", self.strip)]
            .into_iter()
            .filter(|(_, bar)| bar.is_some_and(Bar::wrapped))
            .map(|(name, _)| name)
            .collect()
    }

    /// The width the header's title was given, when that is less than
    /// it may be cut to: the header's end, which never yields, took the
    /// room. A title that needs less than the minimum shows whole.
    fn crowded_header(&self) -> Option<u32> {
        let (shown, needs) = self.header_title?;
        // A pixel of rounding either way is not a cut.
        (shown + 1 < needs.min(self.title_at_least)).then_some(shown)
    }

    /// Where a video's scenes start, when that is lower than the bars and
    /// one attention line should leave them in a window this wide, or
    /// unknown: the scenes always have their bars. The seed's video has
    /// every kind of notice and no question open, so nothing else stands
    /// over its scenes.
    fn low_collection(&self) -> Option<Option<u32>> {
        // By the window's measure: at 125% a window 1000 px wide has the
        // room of one of 800, and at 90% more than its own.
        let scenes = self.place.starts_with("videos-scenes") && self.measure >= SCENES_WINDOW;
        let start = self.start.map(|start| start + self.notices);
        let low = self.attention > self.attention_at_most
            || start.is_none_or(|start| start > SCENES_START_AT_MOST + self.attention);
        (scenes && low).then_some(start)
    }

    /// The shots that should look alike but for their place. The shots
    /// that pick their accent are a group of their own: one of them is in
    /// the color the style's own choice gives the same place, and each
    /// must differ from the others, so every accent reached the screen.
    fn group(&self) -> (String, String, String, u32, u32, bool) {
        (
            self.style.clone(),
            self.theme.clone(),
            self.language.clone(),
            self.width,
            self.height,
            self.picks_accent,
        )
    }
}

fn parse_hex(text: &str) -> Option<[u8; 3]> {
    let value = u32::from_str_radix(text.strip_prefix('#')?, 16).ok()?;
    Some([(value >> 16) as u8, (value >> 8) as u8, value as u8])
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter()
        .zip(b)
        .all(|(x, y)| (i32::from(*x) - i32::from(y)).abs() <= TOLERANCE)
}

/// What one screenshot shows.
struct Seen {
    width: u32,
    height: u32,
    colours: usize,
    top: [u8; 3],
    top_share: f64,
    fingerprint: u64,
}

fn look_at(png: &Path) -> anyhow::Result<Seen> {
    let image = image::open(png)
        .with_context(|| format!("reading {}", png.display()))?
        .to_rgb8();
    let mut counts: HashMap<[u8; 3], usize> = HashMap::new();
    let mut fingerprint: u64 = 0xcbf2_9ce4_8422_2325;
    for pixel in image.pixels() {
        *counts.entry(pixel.0).or_default() += 1;
        for byte in pixel.0 {
            fingerprint = (fingerprint ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
    }
    let total = (image.width() * image.height()).max(1) as f64;
    let (top, top_count) = counts
        .iter()
        .max_by_key(|(_, count)| **count)
        .map(|(colour, count)| (*colour, *count))
        .unwrap_or_default();
    Ok(Seen {
        width: image.width(),
        height: image.height(),
        colours: counts.len(),
        top,
        top_share: top_count as f64 / total,
        fingerprint,
    })
}

pub fn check_shots(folder: &Path) -> anyhow::Result<Value> {
    let mut shots = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        let is_shot = path.extension().is_some_and(|ext| ext == "json")
            && path.with_extension("png").exists();
        if is_shot {
            let shot = Shot::read(&path)?;
            let seen = look_at(&path.with_extension("png"))?;
            shots.push((shot, seen));
        }
    }
    if shots.is_empty() {
        bail!("no screenshots in {}", folder.display());
    }
    shots.sort_by(|a, b| a.0.name.cmp(&b.0.name));

    let mut blank = Vec::new();
    let mut wrong_size = Vec::new();
    let mut off_theme = Vec::new();
    for (shot, seen) in &shots {
        if seen.colours < FEWEST_COLOURS {
            blank.push(json!({ "shot": shot.name, "colours": seen.colours }));
        }
        if (seen.width, seen.height) != (shot.width, shot.height) {
            wrong_size.push(json!({
                "shot": shot.name,
                "size": format!("{}x{}", seen.width, seen.height),
            }));
        }
        if !shot.grounds.iter().any(|ground| near(*ground, seen.top)) {
            off_theme.push(json!({
                "shot": shot.name,
                "most_common": hex(seen.top),
                "share": (seen.top_share * 100.).round(),
                "grounds": shot.grounds.iter().copied().map(hex).collect::<Vec<_>>(),
            }));
        }
    }

    // The interface size on screen is the one the shot's window should
    // show: the chosen one, or the largest the window has room for.
    let mut wrong_interface = Vec::new();
    for (shot, _) in &shots {
        if shot.interface_seen != shot.interface_shown {
            wrong_interface.push(json!({
                "shot": shot.name,
                "shown": shot.interface_seen,
                "expected": shot.interface_shown,
            }));
        }
    }

    // In a base theme the navigation keeps the width its interface style
    // gives it: an entry that needs more (a longer name in a language, a
    // wider family) would show here. A terminal theme's monospace family
    // and a high contrast theme's system font may take more.
    let mut wide_navigation = Vec::new();
    for (shot, _) in &shots {
        let base = bardo_domain::UiTheme::ALL
            .into_iter()
            .find(|theme| theme.code() == shot.theme)
            .is_some_and(|theme| theme.family() == bardo_domain::ThemeFamily::Base);
        if base && shot.navigation > shot.navigation_style {
            wide_navigation.push(json!({
                "shot": shot.name,
                "navigation": shot.navigation,
                "style": shot.navigation_style,
            }));
        }
    }

    // A header or a stage strip is one line in every window, and leaves
    // a video's scenes room to start high.
    let mut wrapped = Vec::new();
    let mut low_collection = Vec::new();
    let mut crowded_header = Vec::new();
    // A toolbar's leading action is never cut by its bar (#637).
    let mut cut_toolbar = Vec::new();
    // A figure's value shows whole in its card (#641).
    let mut held_figure = Vec::new();
    for (shot, _) in &shots {
        if shot.toolbar_cut {
            cut_toolbar.push(json!(shot.name));
        }
        if shot.figure_held {
            held_figure.push(json!(shot.name));
        }
        for bar in shot.wrapped() {
            wrapped.push(json!({ "shot": shot.name, "bar": bar }));
        }
        if let Some(room) = shot.crowded_header() {
            crowded_header.push(json!({
                "shot": shot.name,
                "title": room,
                "at_least": shot.title_at_least,
            }));
        }
        if let Some(start) = shot.low_collection() {
            low_collection.push(json!({
                "shot": shot.name,
                "starts": start,
                "attention": shot.attention,
                "at_most": SCENES_START_AT_MOST + shot.attention.min(shot.attention_at_most),
            }));
        }
    }

    let mut alike = Vec::new();
    let mut by_look: HashMap<_, Vec<&str>> = HashMap::new();
    for (shot, seen) in &shots {
        by_look
            .entry((shot.group(), seen.fingerprint))
            .or_default()
            .push(&shot.name);
    }
    for names in by_look.values().filter(|names| names.len() > 1) {
        alike.push(json!(names));
    }

    let mut same_in_both_languages = Vec::new();
    let mut by_place: HashMap<_, Vec<(&str, u64)>> = HashMap::new();
    for (shot, seen) in &shots {
        by_place
            .entry((
                shot.style.clone(),
                shot.theme.clone(),
                shot.width,
                shot.height,
                shot.place.clone(),
            ))
            .or_default()
            .push((&shot.language, seen.fingerprint));
    }
    let mut compared = 0;
    for (key, languages) in &by_place {
        if languages.len() > 1 {
            compared += 1;
            if languages.iter().all(|(_, look)| *look == languages[0].1) {
                same_in_both_languages.push(json!(format!(
                    "{}-{}-{}x{}-{}",
                    key.0, key.1, key.2, key.3, key.4
                )));
            }
        }
    }

    Ok(json!({
        "shots": shots.len(),
        "groups": shots.iter().map(|(shot, _)| shot.group()).collect::<std::collections::HashSet<_>>().len(),
        "places_in_both_languages": compared,
        "blank": blank,
        "wrong_size": wrong_size,
        "off_theme": off_theme,
        "wrong_interface": wrong_interface,
        "wide_navigation": wide_navigation,
        "wrapped": wrapped,
        "crowded_header": crowded_header,
        "cut_toolbar": cut_toolbar,
        "held_figure": held_figure,
        "low_collection": low_collection,
        "alike": alike,
        "same_in_both_languages": same_in_both_languages,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_read_back_and_compare_with_tolerance() {
        assert_eq!(parse_hex("#F4F1EA"), Some([0xF4, 0xF1, 0xEA]));
        assert_eq!(hex([0xF4, 0xF1, 0xEA]), "#F4F1EA");
        assert!(near([10, 10, 10], [13, 7, 10]));
        assert!(!near([10, 10, 10], [14, 10, 10]));
    }

    fn shot(place: &str, width: u32) -> Shot {
        Shot {
            name: format!("bancada-paper-en-US-{width}x700-{place}"),
            style: "bancada".into(),
            theme: "paper".into(),
            language: "en-US".into(),
            place: place.into(),
            picks_accent: false,
            width,
            height: 700,
            measure: width,
            interface_shown: "100".into(),
            interface_seen: "100".into(),
            grounds: Vec::new(),
            navigation: 204,
            navigation_style: 204,
            header: Some(Bar {
                height: 48,
                line: 48,
            }),
            strip: Some(Bar {
                height: 45,
                line: 44,
            }),
            start: Some(168),
            attention: 0,
            attention_at_most: ATTENTION_AT_MOST,
            notices: 0,
            header_title: Some((160, 312)),
            title_at_least: TITLE_AT_LEAST,
            toolbar_cut: false,
            figure_held: false,
        }
    }

    /// Issue #405: a place in the accent the style picks by itself and
    /// the same place in that color by choice look the same, and are not
    /// compared; two chosen accents are.
    #[test]
    fn the_shots_that_pick_an_accent_are_compared_among_themselves() {
        let own = shot("overview", 1260);
        let mut teal = shot("overview-accent-teal", 1260);
        teal.picks_accent = true;
        let mut blue = shot("overview-accent-blue", 1260);
        blue.picks_accent = true;
        assert_ne!(own.group(), teal.group());
        assert_eq!(teal.group(), blue.group());
    }

    #[test]
    fn a_bar_taller_than_its_line_wrapped() {
        let mut seen = shot("videos-scenes", 1000);
        assert!(seen.wrapped().is_empty());
        seen.strip = Some(Bar {
            height: 92,
            line: 44,
        });
        assert_eq!(seen.wrapped(), ["strip"]);
        seen.header = Some(Bar {
            height: 96,
            line: 48,
        });
        assert_eq!(seen.wrapped(), ["header", "strip"]);
        // A screen with no strip has none to wrap.
        seen.strip = None;
        assert_eq!(seen.wrapped(), ["header"]);
        // The World's kinds take a second line, and no third.
        seen.place = "world".into();
        assert!(seen.wrapped().is_empty());
        seen.header = Some(Bar {
            height: 144,
            line: 48,
        });
        assert_eq!(seen.wrapped(), ["header"]);
    }

    #[test]
    fn a_header_whose_end_leaves_the_title_no_room_is_crowded() {
        let mut seen = shot("videos-scenes", 640);
        assert_eq!(seen.crowded_header(), None);
        seen.header_title = Some((96, 312));
        assert_eq!(seen.crowded_header(), Some(96));
        // A short title shows whole in less than the minimum.
        seen.header_title = Some((62, 62));
        assert_eq!(seen.crowded_header(), None);
        seen.header_title = Some((40, 62));
        assert_eq!(seen.crowded_header(), Some(40));
        // The least is more px where a style's titles are larger.
        seen.header_title = Some((200, 312));
        assert_eq!(seen.crowded_header(), None);
        seen.title_at_least = 267;
        assert_eq!(seen.crowded_header(), Some(200));
        // The editor has no header to crowd.
        seen.header_title = None;
        assert_eq!(seen.crowded_header(), None);
    }

    /// Issue #637: a shot whose toolbar cut its leading action says so.
    #[test]
    fn a_shot_reads_whether_a_toolbar_cut_its_end() {
        let dir = std::env::temp_dir().join(format!("bardo-shot-cut-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let json = |cut: Option<bool>| {
            let mut value = json!({
                "name": "palco-phosphor-pt-BR-1000x700-videos-clips",
                "style": "palco",
                "theme": "phosphor",
                "language": "pt-BR",
                "place": "videos-clips",
                "width": 1000,
                "height": 700,
                "measure": 1000,
                "interface_shown": "100",
                "interface_seen": "100",
                "grounds": ["#0A0F0A"],
            });
            if let Some(cut) = cut {
                value["toolbar_cut"] = json!(cut);
            }
            let path = dir.join("shot.json");
            std::fs::write(&path, value.to_string()).unwrap();
            Shot::read(&path).unwrap().toolbar_cut
        };
        assert!(json(Some(true)));
        assert!(!json(Some(false)));
        // A shot recorded before the walk said it cut nothing.
        assert!(!json(None));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Issue #641: a shot whose figure's value its card did not hold says so.
    #[test]
    fn a_shot_reads_whether_a_figure_was_held() {
        let dir = std::env::temp_dir().join(format!("bardo-shot-figure-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let json = |held: Option<bool>| {
            let mut value = json!({
                "name": "palco-hc-dark-pt-BR-1000x700-videos-render",
                "style": "palco",
                "theme": "hc-dark",
                "language": "pt-BR",
                "place": "videos-render",
                "width": 1000,
                "height": 700,
                "measure": 1000,
                "interface_shown": "100",
                "interface_seen": "100",
                "grounds": ["#000000"],
            });
            if let Some(held) = held {
                value["figure_held"] = json!(held);
            }
            let path = dir.join("shot.json");
            std::fs::write(&path, value.to_string()).unwrap();
            Shot::read(&path).unwrap().figure_held
        };
        assert!(json(Some(true)));
        assert!(!json(Some(false)));
        // A shot recorded before the walk held nothing.
        assert!(!json(None));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_scenes_start_high_under_their_bars() {
        let mut seen = shot("videos-scenes-table", 1000);
        assert_eq!(seen.low_collection(), None);
        seen.start = Some(180);
        assert_eq!(seen.low_collection(), None);
        seen.start = Some(214);
        assert_eq!(seen.low_collection(), Some(Some(214)));
        // One attention line pushes them down by its height, no more.
        seen.start = Some(216);
        seen.attention = 36;
        assert_eq!(seen.low_collection(), None);
        seen.start = Some(217);
        assert_eq!(seen.low_collection(), Some(Some(217)));
        // Two lines of it are no line, and a notice left standing over
        // the scenes is not in it.
        seen.start = Some(216);
        seen.attention = 72;
        assert_eq!(seen.low_collection(), Some(Some(216)));
        seen.attention = 36;
        seen.notices = 40;
        assert_eq!(seen.low_collection(), Some(Some(256)));
        (seen.attention, seen.notices) = (0, 0);
        // The scenes with no bar over them were not measured: that fails.
        seen.start = None;
        assert_eq!(seen.low_collection(), Some(None));
        // By the window's measure (#408): at 125% a window of 1000 px
        // has the room of 800 and is not held to it; at 90% it is.
        assert_eq!(
            Shot {
                start: Some(214),
                measure: 800,
                ..shot("videos-scenes-size-125", 1000)
            }
            .low_collection(),
            None
        );
        assert_eq!(
            Shot {
                start: Some(214),
                measure: 1111,
                ..shot("videos-scenes-size-90", 1000)
            }
            .low_collection(),
            Some(Some(214))
        );
        // Only the scenes are held to it, and only in the wide window.
        assert_eq!(
            Shot {
                start: Some(300),
                ..shot("themes", 1000)
            }
            .low_collection(),
            None
        );
        assert_eq!(
            Shot {
                start: Some(300),
                ..shot("videos-scenes", 640)
            }
            .low_collection(),
            None
        );
    }
}
