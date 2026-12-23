//! What a highlight's render carries beside its captions and credits (#713,
//! docs/spec/highlights.md, *Text and rhythm*): the channel's mark in a
//! corner, a progress bar along the bottom edge, the end card, and the tones
//! that cover words. Like the rest of a plan's text they are shares of the
//! frame, so a preview and a render lay them out alike.

use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::captions::{ass_colour, ass_text, ass_time};
use super::frames::FrameSize;
use super::seconds;

/// The box a mark fits in, as a share of the short side.
const MARK_BOX: f64 = 0.12;
/// Its space from the right edge, as a source's line has from the left.
const MARK_SIDE: f64 = 0.06;
/// What a line of text beside a mark leaves free on the right, as a share
/// of the short side.
pub(super) const MARK_ROOM: f64 = MARK_SIDE + MARK_BOX + 0.03;
/// How thick the bar is, as a share of the short side.
const BAR_THICKNESS: f64 = 0.009;
/// The end card's letters: the channel's name and the lines under it.
const NAME_TEXT: f64 = 0.13;
const CARD_LINE_TEXT: f64 = 0.065;
/// Room beside the end card's text, as a share of the width.
const CARD_MARGIN: f64 = 0.1;
/// The tone that covers a word: the one everybody knows.
const TONE_HERTZ: u32 = 1_000;
/// How long a tone takes to come up and go: enough to make no click.
const TONE_FADE: Duration = Duration::from_millis(5);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Extras {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark: Option<Mark>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar: Option<ProgressBar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_card: Option<EndCard>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tones: Vec<Tone>,
}

/// A picture in the top right corner, from the start to `until`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub source: PathBuf,
    pub until: Duration,
}

/// A bar that fills the width of the bottom edge, full at `until`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ProgressBar {
    pub colour: u32,
    pub until: Duration,
    /// How much of it was over when the plan starts.
    #[serde(default, skip_serializing_if = "Duration::is_zero")]
    pub elapsed: Duration,
}

/// The card the video ends on: a name, and smaller lines under it, over a
/// plain ground. Drawn over what the plan shows then, which is black.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EndCard {
    pub at: Duration,
    pub duration: Duration,
    pub name: String,
    pub lines: Vec<String>,
    pub ground: u32,
    pub ink: u32,
}

/// A tone over the mix.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Tone {
    pub at: Duration,
    pub duration: Duration,
    pub gain_db: f32,
}

impl Extras {
    pub fn is_empty(&self) -> bool {
        *self == Extras::default()
    }

    /// Whether anything of it is drawn as text is.
    pub(super) fn is_drawn(&self) -> bool {
        self.bar.is_some() || self.end_card.is_some()
    }

    /// What is left from `from` on, as if the timeline started there.
    pub(super) fn starting_at(&self, from: Duration) -> Extras {
        let left = |at: Duration, duration: Duration| {
            let skip = from.saturating_sub(at);
            (duration > skip).then(|| (at.saturating_sub(from), duration - skip))
        };
        Extras {
            mark: self
                .mark
                .as_ref()
                .filter(|mark| mark.until > from)
                .map(|mark| Mark {
                    until: mark.until - from,
                    ..mark.clone()
                }),
            bar: self
                .bar
                .filter(|bar| bar.until > from)
                .map(|bar| ProgressBar {
                    until: bar.until - from,
                    elapsed: bar.elapsed + from,
                    ..bar
                }),
            end_card: self.end_card.as_ref().and_then(|card| {
                let (at, duration) = left(card.at, card.duration)?;
                Some(EndCard {
                    at,
                    duration,
                    ..card.clone()
                })
            }),
            tones: self
                .tones
                .iter()
                .filter_map(|tone| {
                    let (at, duration) = left(tone.at, tone.duration)?;
                    Some(Tone {
                        at,
                        duration,
                        ..*tone
                    })
                })
                .collect(),
        }
    }

    /// The style and the events that draw the bar and the card, for the
    /// script the credits are in.
    pub(super) fn style(size: FrameSize) -> String {
        let short = f64::from(size.width.min(size.height));
        let side = (CARD_MARGIN * f64::from(size.width)).round();
        let none = ass_colour(0, 0.0);
        let white = ass_colour(0xFFFFFF, 1.0);
        format!(
            "Style: EndCard,Poppins,{line},{white},{white},{none},{none},-1,0,0,0,100,100,0,0,\
             1,0,0,5,{side},{side},0,1\n\
             Style: Shape,Poppins,20,{white},{white},{none},{none},0,0,0,0,100,100,0,0,\
             1,0,0,7,0,0,0,1\n",
            line = (CARD_LINE_TEXT * short).round().max(1.0),
        )
    }

    pub(super) fn events(&self, size: FrameSize) -> String {
        let FrameSize { width, height } = size;
        let short = f64::from(width.min(height));
        let mut events = String::new();
        if let Some(bar) = self.bar {
            let thick = (BAR_THICKNESS * short).round().max(2.0) as u32;
            let (end, left) = (ass_time(bar.until), bar.until.as_millis().max(1));
            let whole = (bar.elapsed + bar.until).as_secs_f64();
            let from = 100.0 * bar.elapsed.as_secs_f64() / whole.max(0.001);
            let shape = format!("m 0 0 l {width} 0 {width} {thick} 0 {thick}");
            let place = format!("\\pos(0,{})\\p1", height.saturating_sub(thick));
            // Under it, what is left to come, faint.
            events.push_str(&format!(
                "Dialogue: 1,0:00:00.00,{end},Shape,,0,0,0,,{{{place}\\1c{}\\1a&H80&}}{shape}\n\
                 Dialogue: 2,0:00:00.00,{end},Shape,,0,0,0,,\
                 {{{place}\\1c{}\\fscx{from:.2}\\t(0,{left},\\fscx100)}}{shape}\n",
                tag_colour(0),
                tag_colour(bar.colour),
            ));
        }
        if let Some(card) = &self.end_card {
            let (from, to) = (ass_time(card.at), ass_time(card.at + card.duration));
            events.push_str(&format!(
                "Dialogue: 3,{from},{to},Shape,,0,0,0,,{{\\pos(0,0)\\p1\\1c{}}}\
                 m 0 0 l {width} 0 {width} {height} 0 {height}\n",
                tag_colour(card.ground),
            ));
            let name = ass_text(&card.name, false);
            let mut text = format!(
                "{{\\1c{}\\fs{}\\clip(0,0,{width},{height})}}{name}",
                tag_colour(card.ink),
                (NAME_TEXT * short).round().max(1.0),
            );
            if !card.lines.is_empty() {
                let lines: Vec<String> = card
                    .lines
                    .iter()
                    .map(|line| ass_text(line, false))
                    .collect();
                // A thin line of space between the name and the rest.
                text.push_str(&format!(
                    "{{\\fs{gap}}}\\N\\h\\N{{\\r\\1c{}}}{}",
                    tag_colour(card.ink),
                    lines.join("\\N"),
                    gap = (CARD_LINE_TEXT * short * 0.6).round().max(1.0),
                ));
            }
            events.push_str(&format!("Dialogue: 4,{from},{to},EndCard,,0,0,0,,{text}\n"));
        }
        events
    }
}

/// A colour for an override tag: `&HBBGGRR&`.
fn tag_colour(rgb: u32) -> String {
    let (r, g, b) = ((rgb >> 16) & 0xFF, (rgb >> 8) & 0xFF, rgb & 0xFF);
    format!("&H{b:02X}{g:02X}{r:02X}&")
}

impl Mark {
    /// The picture as the graph draws it, labelled `[mark]`, read by
    /// `movie`; and the filter that lays it over what comes before it.
    pub(super) fn chains(&self, movie: &str, size: FrameSize, top: f64) -> (String, String) {
        let short = f64::from(size.width.min(size.height));
        let px = |share: f64| (share * short).round().max(2.0);
        let side = px(MARK_BOX);
        (
            format!(
                "{movie},format=rgba,scale={side}:{side}:force_original_aspect_ratio=decrease\
                 [mark]"
            ),
            format!(
                "overlay=x=W-w-{}:y={}:eof_action=repeat:enable='lt(t,{})'",
                px(MARK_SIDE),
                (top * f64::from(size.height)).round(),
                seconds(self.until),
            ),
        )
    }
}

impl Tone {
    /// The tone where it plays, as a chain of the graph that needs no input.
    pub(super) fn chain(&self, rate: u32) -> String {
        let length = self.duration.as_secs_f64();
        let fade = TONE_FADE.as_secs_f64().min(length / 2.0);
        let delay = (self.at.as_secs_f64() * f64::from(rate)).round() as u64;
        format!(
            "sine=frequency={TONE_HERTZ}:sample_rate={rate}:duration={length:.6},\
             aformat=sample_fmts=fltp:sample_rates={rate}:channel_layouts=stereo,\
             volume={}dB,afade=t=in:st=0:d={fade:.6},afade=t=out:st={:.6}:d={fade:.6},\
             adelay=delays={delay}S:all=1",
            self.gain_db,
            length - fade,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(seconds: f64) -> Duration {
        Duration::from_secs_f64(seconds)
    }

    fn extras() -> Extras {
        Extras {
            mark: Some(Mark {
                source: "mark.png".into(),
                until: secs(10.0),
            }),
            bar: Some(ProgressBar {
                colour: 0xC9A227,
                until: secs(10.0),
                elapsed: Duration::ZERO,
            }),
            end_card: Some(EndCard {
                at: secs(10.0),
                duration: secs(3.0),
                name: "Deep {Sea}".into(),
                lines: vec!["Full video".into(), "The trench".into()],
                ground: 0x101820,
                ink: 0xF4F1EA,
            }),
            tones: vec![Tone {
                at: secs(2.0),
                duration: secs(0.5),
                gain_db: -3.0,
            }],
        }
    }

    #[test]
    fn a_bar_fills_the_bottom_edge_and_goes_on_from_the_playhead() {
        let size = FrameSize::new(1080, 1920);
        let events = extras().events(size);
        // 0.9% of the short side, along the bottom, from nothing to whole.
        assert!(
            events.contains("\\pos(0,1910)\\p1\\1c&H27A2C9&\\fscx0.00\\t(0,10000,\\fscx100)}m 0 0 l 1080 0 1080 10 0 10"),
            "{events}"
        );
        assert!(events.contains("Dialogue: 2,0:00:00.00,0:00:10.00,Shape"));
        let later = extras().starting_at(secs(4.0));
        let events = later.events(size);
        assert!(
            events.contains("\\fscx40.00\\t(0,6000,\\fscx100)"),
            "{events}"
        );
        assert_eq!(later.starting_at(secs(6.0)).bar, None);
    }

    #[test]
    fn the_card_is_drawn_over_its_ground_after_everything_else() {
        let events = extras().events(FrameSize::new(1080, 1920));
        assert!(events.contains("Dialogue: 3,0:00:10.00,0:00:13.00,Shape"));
        assert!(
            events.contains("\\1c&HEAF1F4&\\fs140\\clip(0,0,1080,1920)}Deep \\{Sea\\}"),
            "{events}"
        );
        assert!(events.contains("Full video\\NThe trench"));
        let later = extras().starting_at(secs(11.0));
        let card = later.end_card.clone().unwrap();
        assert_eq!((card.at, card.duration), (Duration::ZERO, secs(2.0)));
        assert_eq!((later.mark, later.bar, later.tones.len()), (None, None, 0));
    }

    #[test]
    fn a_tone_starts_where_it_is_put_and_is_cut_by_a_later_start() {
        let chain = extras().tones[0].chain(48_000);
        assert!(chain.contains("duration=0.500000") && chain.contains("volume=-3dB"));
        assert!(chain.ends_with("adelay=delays=96000S:all=1"), "{chain}");
        let tone = extras().starting_at(secs(2.2)).tones[0];
        assert_eq!((tone.at, tone.duration), (Duration::ZERO, secs(0.3)));
    }

    #[test]
    fn a_plan_without_extras_says_nothing_of_them() {
        assert_eq!(serde_json::to_string(&Extras::default()).unwrap(), "{}");
        let written = serde_json::to_string(&extras()).unwrap();
        assert_eq!(serde_json::from_str::<Extras>(&written).unwrap(), extras());
    }
}
