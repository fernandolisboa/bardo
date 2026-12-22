//! A scene: its brief, its page, and what Bardo adds to the page.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use base64::Engine as _;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Scene {
    pub id: String,
    pub shape: String,
    pub language: String,
    pub seconds: f64,
    pub colours: BTreeMap<String, String>,
    pub narration: String,
    #[serde(skip)]
    pub html: String,
}

/// The typefaces a page may name: (family, weight, file).
const FONTS: &[(&str, u32, &[u8])] = &[
    (
        "Anton",
        400,
        include_bytes!("../../../crates/media/fonts/Anton-Regular.ttf"),
    ),
    (
        "Poppins",
        700,
        include_bytes!("../../../crates/media/fonts/Poppins-Bold.ttf"),
    ),
    (
        "Barlow",
        400,
        include_bytes!("../../../crates/media/fonts/Barlow-Regular.ttf"),
    ),
    (
        "Barlow",
        600,
        include_bytes!("../../../crates/media/fonts/Barlow-SemiBold.ttf"),
    ),
    (
        "JetBrains Mono",
        400,
        include_bytes!("../../../crates/media/fonts/JetBrainsMono-Regular.ttf"),
    ),
    (
        "JetBrains Mono",
        700,
        include_bytes!("../../../crates/media/fonts/JetBrainsMono-Bold.ttf"),
    ),
];

/// The policy a page is served with: its own styles and Bardo's fonts.
pub const POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; font-src data:; \
     base-uri 'none'; form-action 'none'; sandbox";

/// What a page may not hold, whatever the browser would do with it.
const BANNED: &[&str] = &[
    "<script",
    "<iframe",
    "<object",
    "<embed",
    "<link",
    "http-equiv",
    "<img",
    "<image",
    "<video",
    "<audio",
    "<form",
    "<base",
    "<animate",
    "<set",
    "<foreignobject",
    "@import",
    "image-set",
    "http:",
    "https:",
    "file:",
    "javascript:",
    "src=",
    "srcset",
];

impl Scene {
    pub fn load(folder: &Path, pages: &str) -> anyhow::Result<Vec<Self>> {
        let list = std::fs::read_to_string(folder.join("scenes.json"))?;
        let mut scenes: Vec<Self> = serde_json::from_str(&list)?;
        for scene in &mut scenes {
            let page = folder.join(pages).join(format!("{}.html", scene.id));
            scene.html = std::fs::read_to_string(&page)
                .map_err(|error| anyhow::anyhow!("{}: {error}", page.display()))?;
        }
        Ok(scenes)
    }

    pub fn size(&self) -> (u32, u32) {
        if self.shape == "vertical" {
            (1080, 1920)
        } else {
            (1920, 1080)
        }
    }

    /// Left, top, right and bottom of what captions and buttons leave free:
    /// the composed scenes' room (`card_room` above the caption band).
    pub fn room(&self) -> (u32, u32, u32, u32) {
        if self.shape == "vertical" {
            (76, 173, 918, 1190)
        } else {
            (134, 86, 1786, 670)
        }
    }

    /// When each word starts. The spike has no narration, so words share the
    /// time from 0.1 s to 0.4 s before the end by their letters.
    pub fn words(&self) -> Vec<f64> {
        let words: Vec<&str> = self.narration.split_whitespace().collect();
        let weight = |word: &str| word.chars().count() as f64 + 1.5;
        let all: f64 = words.iter().map(|word| weight(word)).sum();
        let mut at = 0.1;
        words
            .iter()
            .map(|word| {
                let start = at;
                at += (self.seconds - 0.5) * weight(word) / all;
                (start * 1000.0).round() / 1000.0
            })
            .collect()
    }

    /// Why the page is refused before any browser sees it. A search for
    /// words, which a page can be written around: what holds is the guards.
    /// The feature must read the page and allow only what it knows.
    pub fn refusals(&self) -> Vec<String> {
        let page = self.html.to_lowercase();
        let mut found: Vec<String> = BANNED
            .iter()
            .filter(|banned| page.contains(*banned))
            .map(|banned| format!("holds {banned}"))
            .collect();
        if page
            .split("url(")
            .skip(1)
            .any(|rest| !rest.trim_start_matches([' ', '"', '\'']).starts_with('#'))
        {
            found.push("holds an address in url()".to_owned());
        }
        let squeezed: String = page.split_whitespace().collect();
        if squeezed
            .split("href=")
            .skip(1)
            .any(|rest| !rest.trim_start_matches(['"', '\'']).starts_with('#'))
        {
            found.push("holds an address in href".to_owned());
        }
        // The property, not the word: a scene may speak of a transition.
        if ["transition:", "transition-"].iter().any(|property| {
            squeezed
                .match_indices(property)
                .any(|(at, _)| squeezed[..at].ends_with(['{', ';', '"', '\'', '/']))
        }) {
            found.push("holds a transition".to_owned());
        }
        let words = self.narration.split_whitespace().count();
        if page.split("--w").skip(1).any(|rest| {
            let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            rest[..digits]
                .parse()
                .is_ok_and(|word: usize| word >= words)
        }) {
            found.push("waits for a word the narration does not have".to_owned());
        }
        found
    }

    /// The page as filmed: fonts, colours and word times put at the head's
    /// start, so the page's own styles come after them.
    pub fn page(&self) -> String {
        let mut style = String::from("<style>");
        for (family, weight, file) in FONTS {
            let data = base64::engine::general_purpose::STANDARD.encode(file);
            let _ = write!(
                style,
                "@font-face{{font-family:'{family}';font-weight:{weight};\
                 src:url(data:font/ttf;base64,{data})}}"
            );
        }
        style.push_str(":root{");
        for (name, colour) in &self.colours {
            let _ = write!(style, "--{name}:{colour};");
        }
        for (index, start) in self.words().iter().enumerate() {
            let _ = write!(style, "--w{index}:{start}s;");
        }
        let _ = write!(
            style,
            "--end:{}s}}html{{overflow:hidden;font-synthesis:none}}\
             *,*::before,*::after{{animation-play-state:paused!important}}</style>",
            self.seconds
        );
        match self.html.find("<head>") {
            Some(at) => {
                let (before, after) = self.html.split_at(at + "<head>".len());
                format!("{before}{style}{after}")
            }
            None => format!("<!DOCTYPE html><head>{style}</head>{}", self.html),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(html: &str) -> Scene {
        Scene {
            id: "x".into(),
            shape: "vertical".into(),
            language: "pt-BR".into(),
            seconds: 5.0,
            colours: BTreeMap::from([("ink".into(), "#ffffff".into())]),
            narration: "A Lua puxa o oceano".into(),
            html: html.into(),
        }
    }

    #[test]
    fn a_page_gets_its_word_times_before_its_own_styles() {
        let page = scene("<!DOCTYPE html><html><head><style>b{}</style></head></html>").page();
        let words = page.find("--w0:0.1s").expect("the first word's time");
        assert!(words < page.find("b{}").expect("the page's own style"));
        assert!(page.contains("--w4:") && !page.contains("--w5:"));
        assert!(page.starts_with("<!DOCTYPE html>"));
    }

    #[test]
    fn words_start_in_order_and_inside_the_scene() {
        let words = scene("").words();
        assert!(words.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(words[words.len() - 1] < 4.6);
    }

    #[test]
    fn a_page_that_reaches_out_is_refused() {
        for page in [
            "<p style='fill:url(#a)'>",
            "<p style='fill:url(\"#a\")'>",
            "<use href='#a'/>",
            "<p>The energy transition: a story</p>",
            "<p style='animation-delay:var(--w4)'>",
        ] {
            assert_eq!(scene(page).refusals(), Vec::<String>::new(), "{page}");
        }
        for page in [
            "<SCRIPT>",
            "<img src=x>",
            "<style>@import 'x'",
            "<p style='background:url(//x)'>",
            "<svg><animate/></svg>",
            "<meta content='0;url=//x' http-equiv=refresh>",
            "<use href = '//x/a.svg#b'/>",
            "<p style='background:image-set(\"//x\" 1x)'>",
            "<style>p{color:red; transition: all 1s}</style>",
            "<p style='animation-delay:var(--w5)'>",
        ] {
            assert!(!scene(page).refusals().is_empty(), "{page}");
        }
    }

    #[test]
    fn every_scene_of_the_spike_reads_and_is_allowed() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenes");
        for pages in ["first", "final"] {
            let scenes = Scene::load(&folder, pages).expect("the scenes read");
            assert_eq!(scenes.len(), 20);
            for scene in scenes {
                assert_eq!(scene.refusals(), Vec::<String>::new(), "{}", scene.id);
                assert!(scene.html.len() <= 12_000, "{} is too long", scene.id);
            }
        }
    }
}
