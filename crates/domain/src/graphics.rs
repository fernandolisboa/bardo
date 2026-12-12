//! A channel's **graphics** (docs/spec/composed-scenes.md § *Graphics*):
//! how its composed scenes look. Five colours, a type pair, the corners
//! and the line weight, kept by the channel and by a loose video's
//! settings; a video is pinned to the graphics it was published or
//! exported with. Not a *look*, which is what a picture is drawn in.

use std::fmt;

use serde_json::{Map, Value};

use crate::{RepositoryError, VideoProjectId};

/// An sRGB colour, written `#rrggbb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Reads `#rrggbb` (either case).
    pub fn parse(text: &str) -> Option<Self> {
        let hex = text.strip_prefix('#')?;
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let byte = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
        Some(Self(byte(0)?, byte(2)?, byte(4)?))
    }

    /// Its relative luminance, by the WCAG 2 formula.
    pub fn luminance(self) -> f64 {
        let channel = |value: u8| {
            let c = f64::from(value) / 255.0;
            if c <= 0.039_28 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(self.0) + 0.7152 * channel(self.1) + 0.0722 * channel(self.2)
    }

    /// The contrast ratio between two colours, from 1 to 21.
    pub fn contrast(self, other: Rgb) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }
}

/// The five colours of a channel's graphics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GraphicsColours {
    pub ground: Rgb,
    /// A second ground for a vertical gradient, or none.
    pub ground_end: Option<Rgb>,
    /// Text.
    pub ink: Rgb,
    /// Bars, dots and big numbers.
    pub accent: Rgb,
    /// Secondary text and lines.
    pub muted: Rgb,
}

/// A display typeface for titles and big numbers and a text typeface for
/// labels and lines, shipped with Bardo under the SIL Open Font License.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TypePair {
    /// Anton Regular and Poppins Bold, the fonts `bardo-media` ships.
    #[default]
    Poster,
}

impl TypePair {
    pub const ALL: [TypePair; 1] = [TypePair::Poster];

    pub fn code(self) -> &'static str {
        match self {
            TypePair::Poster => "poster",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|pair| pair.code() == code)
    }
}

/// The corners of bars and boxes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Corners {
    Square,
    #[default]
    Soft,
    Round,
}

impl Corners {
    pub const ALL: [Corners; 3] = [Corners::Square, Corners::Soft, Corners::Round];

    pub fn code(self) -> &'static str {
        match self {
            Corners::Square => "square",
            Corners::Soft => "soft",
            Corners::Round => "round",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|corners| corners.code() == code)
    }
}

/// How heavy lines are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LineWeight {
    Thin,
    #[default]
    Regular,
    Bold,
}

impl LineWeight {
    pub const ALL: [LineWeight; 3] = [LineWeight::Thin, LineWeight::Regular, LineWeight::Bold];

    pub fn code(self) -> &'static str {
        match self {
            LineWeight::Thin => "thin",
            LineWeight::Regular => "regular",
            LineWeight::Bold => "bold",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|weight| weight.code() == code)
    }
}

/// How a channel's composed scenes look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Graphics {
    pub colours: GraphicsColours,
    pub type_pair: TypePair,
    pub corners: Corners,
    pub weight: LineWeight,
}

/// A colour pair of graphics that reads poorly: the form warns and never
/// refuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContrastWarning {
    /// Ink on a ground (the first or the gradient's second) under 4.5:1.
    Ink,
    /// The accent on a ground under 3:1.
    Accent,
    /// Muted on a ground under 3:1.
    Muted,
}

impl Graphics {
    /// The contrast warnings of its colours, by the WCAG relative
    /// luminance formula.
    pub fn contrast_warnings(&self) -> Vec<ContrastWarning> {
        let grounds: Vec<Rgb> = std::iter::once(self.colours.ground)
            .chain(self.colours.ground_end)
            .collect();
        let under = |colour: Rgb, ratio: f64| grounds.iter().any(|g| g.contrast(colour) < ratio);
        [
            (ContrastWarning::Ink, self.colours.ink, 4.5),
            (ContrastWarning::Accent, self.colours.accent, 3.0),
            (ContrastWarning::Muted, self.colours.muted, 3.0),
        ]
        .into_iter()
        .filter(|(_, colour, ratio)| under(*colour, *ratio))
        .map(|(warning, _, _)| warning)
        .collect()
    }

    /// Its stored text: JSON, keys in order.
    pub fn to_json(&self) -> String {
        let mut map = Map::new();
        let colours = &self.colours;
        map.insert("ground".into(), Value::from(colours.ground.to_string()));
        if let Some(end) = colours.ground_end {
            map.insert("ground_end".into(), Value::from(end.to_string()));
        }
        map.insert("ink".into(), Value::from(colours.ink.to_string()));
        map.insert("accent".into(), Value::from(colours.accent.to_string()));
        map.insert("muted".into(), Value::from(colours.muted.to_string()));
        map.insert("type_pair".into(), Value::from(self.type_pair.code()));
        map.insert("corners".into(), Value::from(self.corners.code()));
        map.insert("weight".into(), Value::from(self.weight.code()));
        Value::Object(map).to_string()
    }

    /// Reads its stored text. `None` for text that is not graphics this
    /// Bardo knows (a type pair of a newer one).
    pub fn from_json(text: &str) -> Option<Self> {
        let Value::Object(map) = serde_json::from_str::<Value>(text).ok()? else {
            return None;
        };
        const KEYS: [&str; 8] = [
            "ground",
            "ground_end",
            "ink",
            "accent",
            "muted",
            "type_pair",
            "corners",
            "weight",
        ];
        if map.keys().any(|key| !KEYS.contains(&key.as_str())) {
            return None;
        }
        let text = |key: &str| map.get(key).and_then(Value::as_str);
        let colour = |key: &str| text(key).and_then(Rgb::parse);
        let ground_end = match map.get("ground_end") {
            None => None,
            Some(_) => Some(colour("ground_end")?),
        };
        Some(Self {
            colours: GraphicsColours {
                ground: colour("ground")?,
                ground_end,
                ink: colour("ink")?,
                accent: colour("accent")?,
                muted: colour("muted")?,
            },
            type_pair: TypePair::from_code(text("type_pair")?)?,
            corners: Corners::from_code(text("corners")?)?,
            weight: LineWeight::from_code(text("weight")?)?,
        })
    }

    /// A fingerprint of what it draws, for a composed clip's fingerprint.
    pub fn code(&self) -> String {
        self.to_json()
    }
}

impl Default for Graphics {
    fn default() -> Self {
        STARTING_GRAPHICS[0].graphics
    }
}

/// One entry of the catalog of starting graphics: a name for what it
/// suits, and its graphics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartingGraphics {
    /// Stable code; its name on screen comes from the locale files.
    pub code: &'static str,
    pub graphics: Graphics,
}

// One line per entry reads better in the catalog than a struct literal.
#[allow(clippy::too_many_arguments)]
const fn starting(
    code: &'static str,
    ground: Rgb,
    ground_end: Option<Rgb>,
    ink: Rgb,
    accent: Rgb,
    muted: Rgb,
    corners: Corners,
    weight: LineWeight,
) -> StartingGraphics {
    StartingGraphics {
        code,
        graphics: Graphics {
            colours: GraphicsColours {
                ground,
                ground_end,
                ink,
                accent,
                muted,
            },
            type_pair: TypePair::Poster,
            corners,
            weight,
        },
    }
}

/// The starting graphics a new channel takes from (the first no other
/// channel of the profile uses). Each passes the form's contrast checks;
/// a test holds them to it. Only *Poster* ships for now: the graphics
/// slice (#504) adds type pairs and may move entries onto them.
pub const STARTING_GRAPHICS: [StartingGraphics; 8] = [
    // Deep night blue with a warm gold: explainers, science, history.
    starting(
        "night",
        Rgb(0x0e, 0x14, 0x24),
        Some(Rgb(0x1b, 0x26, 0x40)),
        Rgb(0xf4, 0xf1, 0xea),
        Rgb(0xf2, 0xb1, 0x34),
        Rgb(0x9a, 0xa3, 0xb5),
        Corners::Soft,
        LineWeight::Regular,
    ),
    // Paper white with ink black and a red accent: news, finance.
    starting(
        "paper",
        Rgb(0xf6, 0xf3, 0xec),
        None,
        Rgb(0x16, 0x16, 0x16),
        Rgb(0xc8, 0x2f, 0x2f),
        Rgb(0x5c, 0x5a, 0x55),
        Corners::Square,
        LineWeight::Regular,
    ),
    // Charcoal with an electric green: tech, games.
    starting(
        "terminal",
        Rgb(0x12, 0x14, 0x13),
        None,
        Rgb(0xe8, 0xf0, 0xea),
        Rgb(0x3d, 0xdc, 0x84),
        Rgb(0x8c, 0x99, 0x91),
        Corners::Square,
        LineWeight::Thin,
    ),
    // Plum with coral: lifestyle, stories.
    starting(
        "dusk",
        Rgb(0x2a, 0x14, 0x2e),
        Some(Rgb(0x45, 0x1f, 0x45)),
        Rgb(0xfb, 0xee, 0xe8),
        Rgb(0xff, 0x7a, 0x5c),
        Rgb(0xc4, 0xa7, 0xbf),
        Corners::Round,
        LineWeight::Regular,
    ),
    // Forest green with cream and amber: nature, travel.
    starting(
        "forest",
        Rgb(0x10, 0x26, 0x1c),
        None,
        Rgb(0xf3, 0xef, 0xdf),
        Rgb(0xf0, 0xa2, 0x3b),
        Rgb(0x9d, 0xb3, 0xa4),
        Corners::Soft,
        LineWeight::Bold,
    ),
    // Sand with deep teal: health, education.
    starting(
        "sand",
        Rgb(0xef, 0xe6, 0xd6),
        None,
        Rgb(0x1f, 0x2a, 0x2e),
        Rgb(0x0f, 0x6e, 0x75),
        Rgb(0x5f, 0x66, 0x66),
        Corners::Round,
        LineWeight::Regular,
    ),
    // Black with a hot yellow: sport, true crime, mysteries.
    starting(
        "signal",
        Rgb(0x0a, 0x0a, 0x0a),
        None,
        Rgb(0xff, 0xff, 0xff),
        Rgb(0xff, 0xd6, 0x00),
        Rgb(0x9e, 0x9e, 0x9e),
        Corners::Square,
        LineWeight::Bold,
    ),
    // Slate with sky blue: business, how-to.
    starting(
        "slate",
        Rgb(0x1e, 0x27, 0x33),
        Some(Rgb(0x2b, 0x37, 0x47)),
        Rgb(0xee, 0xf2, 0xf6),
        Rgb(0x5e, 0xb8, 0xff),
        Rgb(0x9a, 0xa8, 0xb8),
        Corners::Soft,
        LineWeight::Thin,
    ),
];

/// Persistence port for pinned graphics: the copy of its graphics a video
/// keeps once it was published or exported, read instead of its
/// channel's or settings' from then on. Goes with its video.
pub trait PinnedGraphicsRepository: Send + Sync {
    /// The copy `video` keeps; `None` when it follows its channel's or
    /// settings', or keeps one this Bardo cannot read.
    fn pinned_graphics(&self, video: VideoProjectId) -> Result<Option<Graphics>, RepositoryError>;

    /// Keeps `graphics` as `video`'s copy, replacing any.
    fn pin_graphics(
        &self,
        video: VideoProjectId,
        graphics: &Graphics,
    ) -> Result<(), RepositoryError>;

    /// Drops `video`'s copy: it follows its channel's or settings' again.
    fn unpin_graphics(&self, video: VideoProjectId) -> Result<(), RepositoryError>;
}

impl<T: PinnedGraphicsRepository + ?Sized> PinnedGraphicsRepository for std::sync::Arc<T> {
    fn pinned_graphics(&self, video: VideoProjectId) -> Result<Option<Graphics>, RepositoryError> {
        (**self).pinned_graphics(video)
    }

    fn pin_graphics(
        &self,
        video: VideoProjectId,
        graphics: &Graphics,
    ) -> Result<(), RepositoryError> {
        (**self).pin_graphics(video, graphics)
    }

    fn unpin_graphics(&self, video: VideoProjectId) -> Result<(), RepositoryError> {
        (**self).unpin_graphics(video)
    }
}

/// The graphics a new channel starts with: the first starting graphics no
/// channel of the profile uses (`taken`), or the first when all are taken.
pub fn starting_graphics(taken: &[Graphics]) -> Graphics {
    STARTING_GRAPHICS
        .iter()
        .find(|start| !taken.contains(&start.graphics))
        .unwrap_or(&STARTING_GRAPHICS[0])
        .graphics
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_read_and_write_as_hex() {
        assert_eq!(Rgb::parse("#0E1424"), Some(Rgb(0x0e, 0x14, 0x24)));
        assert_eq!(Rgb(0x0e, 0x14, 0x24).to_string(), "#0e1424");
        for wrong in ["0e1424", "#0e142", "#0e14245", "#0g1424", ""] {
            assert_eq!(Rgb::parse(wrong), None, "{wrong}");
        }
        let (white, black) = (Rgb(255, 255, 255), Rgb(0, 0, 0));
        assert!((white.contrast(black) - 21.0).abs() < 1e-9);
        assert!((black.contrast(black) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn graphics_keep_their_stored_text() {
        for start in STARTING_GRAPHICS {
            let text = start.graphics.to_json();
            assert_eq!(
                Graphics::from_json(&text),
                Some(start.graphics),
                "{}",
                start.code
            );
        }
        let text = Graphics::default().to_json();
        assert_eq!(
            Graphics::from_json(&text.replace("poster", "inter")),
            None,
            "a type pair of a newer Bardo"
        );
        assert_eq!(
            Graphics::from_json(&text.replace("\"ink\"", "\"glow\":1,\"ink\"")),
            None
        );
        assert_eq!(Graphics::from_json("not json"), None);
    }

    #[test]
    fn every_starting_graphics_is_distinct_and_reads_well() {
        for (index, start) in STARTING_GRAPHICS.iter().enumerate() {
            assert_eq!(start.graphics.contrast_warnings(), [], "{}", start.code);
            assert!(
                STARTING_GRAPHICS[..index]
                    .iter()
                    .all(|other| other.graphics != start.graphics && other.code != start.code)
            );
        }
    }

    #[test]
    fn poor_contrast_warns() {
        let mut graphics = Graphics::default();
        graphics.colours.ink = graphics.colours.ground;
        graphics.colours.muted = graphics.colours.ground;
        assert_eq!(
            graphics.contrast_warnings(),
            [ContrastWarning::Ink, ContrastWarning::Muted]
        );
        let mut gradient = Graphics::default();
        gradient.colours.ground_end = Some(gradient.colours.accent);
        assert!(
            gradient
                .contrast_warnings()
                .contains(&ContrastWarning::Accent)
        );
    }

    #[test]
    fn a_new_channel_takes_the_first_starting_graphics_no_other_uses() {
        let all: Vec<Graphics> = STARTING_GRAPHICS.iter().map(|s| s.graphics).collect();
        assert_eq!(starting_graphics(&[]), all[0]);
        assert_eq!(starting_graphics(&all[..1]), all[1]);
        assert_eq!(starting_graphics(&[all[0], all[2]]), all[1]);
        assert_eq!(starting_graphics(&all), all[0], "all taken: the first");
    }
}
