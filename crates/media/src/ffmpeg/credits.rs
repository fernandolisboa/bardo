//! Credits drawn over the picture (#442, docs/spec/dossier.md
//! *Originality and disclosure*): the pages of an attribution card the
//! render ends on, and a clip's credit in its corner while it plays
//! (*Credit on screen while it plays*). Drawn by libass in the fonts Bardo
//! ships, like captions, at sizes that are shares of the frame, so a
//! preview and a render lay them out alike.

use std::time::Duration;

use bardo_domain::{CARD_SIDE, CARD_TEXT, CARD_TOP};
use serde::{Deserialize, Serialize};

use super::captions::{ass_colour, ass_text, ass_time};
use super::extras::{Extras, MARK_ROOM};
use super::frames::FrameSize;

/// A clip's credit letters, as a share of the frame's short side.
const CORNER_TEXT: f64 = 0.026;
/// Space kept around a clip's credit, as a share of the short side.
const CORNER_MARGIN: f64 = 0.035;
/// A source's letters, as a share of the short side.
const SOURCE_TEXT: f64 = 0.045;
/// Space beside a source's line, as a share of the short side: the sides
/// the networks ask to keep clear on a vertical video.
const SOURCE_SIDE: f64 = 0.06;
/// How far down a source's line starts, as a share of the height: under
/// what the networks draw over a vertical video, and near the top of any
/// other.
const SOURCE_TOP_UPRIGHT: f64 = 0.145;
const SOURCE_TOP: f64 = 0.1;

/// An opening line's letters, as a share of the short side.
const OPENING_TEXT: f64 = 0.08;
/// How far down it starts, as a share of the height: under two lines of a
/// source.
const OPENING_TOP_UPRIGHT: f64 = 0.225;
const OPENING_TOP: f64 = 0.23;
/// Space beside it, as a share of the width.
const OPENING_SIDE: f64 = 0.09;
/// How far its band reaches past its letters, as a share of the short side.
const OPENING_PAD: f64 = 0.018;

fn upright(size: FrameSize) -> bool {
    size.height > size.width
}

/// How far down a source's line starts in frames of `size`, as a share of
/// the height.
pub(super) fn source_top(size: FrameSize) -> f64 {
    if upright(size) {
        SOURCE_TOP_UPRIGHT
    } else {
        SOURCE_TOP
    }
}

/// Where a credit is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CreditPlace {
    /// A page of the attribution card: its lines one under the other from
    /// the top, at the card's fixed size, over black.
    Page,
    /// A clip's credit, small, in the top left corner, over the clip.
    Corner,
    /// Whose video this was taken from (#709), larger than a clip's credit
    /// and further down: what the networks draw over the top of a vertical
    /// video does not cover it, and no clip's credit is under it.
    Source,
    /// A highlight's opening line (#713): large, in the middle of the
    /// width, under where a source is named.
    Opening,
    /// An opening line with no source named over it: where the source would
    /// be, unless a mark leaves it too little room there.
    OpeningAlone,
}

/// Credit text drawn over the plan's timeline from `at` for `duration`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreditText {
    pub lines: Vec<String>,
    pub at: Duration,
    pub duration: Duration,
    pub place: CreditPlace,
}

/// The credits from `from` on, as if the timeline started there.
pub(super) fn starting_at(credits: &[CreditText], from: Duration) -> Vec<CreditText> {
    credits
        .iter()
        .filter(|credit| credit.at + credit.duration > from)
        .map(|credit| {
            let skip = from.saturating_sub(credit.at);
            CreditText {
                at: credit.at.saturating_sub(from),
                duration: credit.duration - skip,
                ..credit.clone()
            }
        })
        .collect()
}

/// The ASS script drawing `credits`, and the bar and the card of `extras`,
/// on frames of `size`.
pub(super) fn script(credits: &[CreditText], extras: &Extras, size: FrameSize) -> String {
    let (width, height) = (f64::from(size.width), f64::from(size.height));
    let short = width.min(height);
    let px = |share: f64| (share * short).round().max(1.0);
    let side = (CARD_SIDE * width).round();
    let top = (CARD_TOP * height).round();
    let corner = px(CORNER_MARGIN);
    let white = ass_colour(0xFFFFFF, 1.0);
    let opening_side = (OPENING_SIDE * width).round();
    let opening_top = if upright(size) {
        OPENING_TOP_UPRIGHT * height
    } else {
        OPENING_TOP * height
    }
    .round();
    let source_top = (source_top(size) * height).round();
    // Beside a mark an upright frame has no room for a large line.
    let (alone_side, alone_top) = match extras.mark {
        Some(_) if upright(size) => (opening_side, opening_top),
        Some(_) => (opening_side.max(px(MARK_ROOM)), source_top),
        None => (opening_side, source_top),
    };
    let mut script = format!(
        "[Script Info]\n\
         ScriptType: v4.00+\n\
         PlayResX: {}\n\
         PlayResY: {}\n\
         WrapStyle: 0\n\
         ScaledBorderAndShadow: yes\n\
         \n\
         [V4+ Styles]\n\
         Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, \
         BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, \
         BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         Style: Page,Poppins,{page},{white},{white},{none},{none},-1,0,0,0,100,100,0,0,\
         1,0,0,8,{side},{side},{top},1\n\
         Style: Corner,Poppins,{small},{white},{white},{none},{band},-1,0,0,0,100,100,0,0,\
         4,{pad},0,7,{corner},{corner},{corner},1\n\
         Style: Source,Poppins,{source},{white},{white},{none},{band},-1,0,0,0,100,100,0,0,\
         4,{pad},0,7,{source_side},{source_right},{source_top},1\n\
         Style: Opening,Poppins,{opening},{white},{white},{none},{band},-1,0,0,0,100,100,0,0,\
         4,{opening_pad},0,8,{opening_side},{opening_side},{opening_top},1\n\
         Style: OpeningAlone,Poppins,{opening},{white},{white},{none},{band},-1,0,0,0,100,100,0,0,\
         4,{opening_pad},0,8,{alone_side},{alone_side},{alone_top},1\n\
         {extra_styles}\
         \n\
         [Events]\n\
         Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
        size.width,
        size.height,
        page = px(CARD_TEXT),
        small = px(CORNER_TEXT),
        source = px(SOURCE_TEXT),
        source_side = px(SOURCE_SIDE),
        // A mark in the other corner keeps its room.
        source_right = px(if extras.mark.is_some() {
            MARK_ROOM
        } else {
            SOURCE_SIDE
        }),
        opening = px(OPENING_TEXT),
        opening_pad = px(OPENING_PAD),
        extra_styles = if extras.is_drawn() {
            Extras::style(size)
        } else {
            String::new()
        },
        none = ass_colour(0, 0.0),
        band = ass_colour(0, 0.6),
        pad = px(0.008),
    );
    for credit in credits {
        let (from, to) = (ass_time(credit.at), ass_time(credit.at + credit.duration));
        if from == to || credit.lines.is_empty() {
            continue;
        }
        let style = match credit.place {
            CreditPlace::Page => "Page",
            CreditPlace::Corner => "Corner",
            CreditPlace::Source => "Source",
            CreditPlace::Opening => "Opening",
            CreditPlace::OpeningAlone => "OpeningAlone",
        };
        let text = credit
            .lines
            .iter()
            .map(|line| ass_text(line, false))
            .collect::<Vec<_>>()
            .join("\\N");
        // A page never draws past the frame, whatever the fonts do.
        let clip = match credit.place {
            CreditPlace::Page => format!("{{\\clip(0,0,{},{})}}", size.width, size.height),
            _ => String::new(),
        };
        script.push_str(&format!(
            "Dialogue: 0,{from},{to},{style},,0,0,0,,{clip}{text}\n"
        ));
    }
    script.push_str(&extras.events(size));
    script
}

#[cfg(test)]
mod tests {
    use super::*;

    fn credit(place: CreditPlace, at: u64, length: u64) -> CreditText {
        CreditText {
            lines: vec!["Credits".into(), "\u{201c}A {b}\u{201d} by C".into()],
            at: Duration::from_secs(at),
            duration: Duration::from_secs(length),
            place,
        }
    }

    #[test]
    fn pages_and_corner_credits_are_drawn_in_their_styles() {
        let script = script(
            &[
                credit(CreditPlace::Page, 10, 3),
                credit(CreditPlace::Corner, 2, 4),
            ],
            &Extras::default(),
            FrameSize::new(1080, 1920),
        );
        assert!(script.contains("PlayResX: 1080") && script.contains("PlayResY: 1920"));
        // The card's fixed size: 4% of the short side.
        assert!(script.contains("Style: Page,Poppins,43,"));
        assert!(script.contains("Dialogue: 0,0:00:10.00,0:00:13.00,Page,,0,0,0,,{\\clip(0,0,1080,1920)}Credits\\N\u{201c}A \\{b\\}\u{201d} by C"));
        assert!(script.contains("Dialogue: 0,0:00:02.00,0:00:06.00,Corner,,0,0,0,,Credits\\N"));
    }

    #[test]
    fn a_source_is_named_under_what_the_networks_draw_at_the_top() {
        let script = script(
            &[credit(CreditPlace::Source, 0, 5)],
            &Extras::default(),
            FrameSize::new(1080, 1920),
        );
        assert!(script.contains("Style: Source,Poppins,49,"));
        assert!(script.contains(",7,65,65,278,1\n"), "{script}");
        assert!(
            script.contains("Dialogue: 0,0:00:00.00,0:00:05.00,Source,,0,0,0,,Credits\\N"),
            "{script}"
        );
    }

    #[test]
    fn an_opening_line_goes_up_when_no_source_is_over_it_and_a_mark_leaves_room() {
        let style = |size: FrameSize, mark: bool| {
            let extras = Extras {
                mark: mark.then(|| crate::ffmpeg::Mark {
                    source: "mark.png".into(),
                    until: Duration::from_secs(5),
                }),
                ..Extras::default()
            };
            let script = script(&[credit(CreditPlace::OpeningAlone, 0, 3)], &extras, size);
            assert!(script.contains("0:00:03.00,OpeningAlone,"), "{script}");
            let style = |name: &str| {
                let line = script.lines().find(|line| line.starts_with(name)).unwrap();
                line.rsplit(',')
                    .skip(1)
                    .take(3)
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            (style("Style: Opening,"), style("Style: OpeningAlone,"))
        };
        let (wide, upright) = (FrameSize::new(1920, 1080), FrameSize::new(1080, 1920));
        assert_eq!(style(wide, false).0, "248 173 173");
        assert_eq!(style(wide, false).1, "108 173 173");
        assert_eq!(style(wide, true).1, "108 227 227");
        assert_eq!(style(upright, false).1, "278 97 97");
        assert_eq!(style(upright, true).1, style(upright, true).0);
    }

    #[test]
    fn starting_later_moves_the_credits_with_the_picture() {
        let later = starting_at(
            &[
                credit(CreditPlace::Corner, 2, 4),
                credit(CreditPlace::Page, 10, 3),
            ],
            Duration::from_secs(5),
        );
        assert_eq!(later.len(), 2);
        assert_eq!(later[0].at, Duration::ZERO);
        assert_eq!(later[0].duration, Duration::from_secs(1));
        assert_eq!(later[1].at, Duration::from_secs(5));
        assert!(starting_at(&later, Duration::from_secs(9)).is_empty());
    }
}
