//! Credits drawn over the picture (#442, docs/spec/dossier.md
//! *Originality and disclosure*): the pages of an attribution card the
//! render ends on, and a clip's credit in its corner while it plays
//! (*Credit on screen while it plays*). Drawn by libass in the fonts Bardo
//! ships, like captions, at sizes that are shares of the frame, so a
//! preview and a render lay them out alike.

use std::time::Duration;

use bardo_domain::{CARD_SIDE, CARD_TEXT, CARD_TOP};
use serde::{Deserialize, Serialize};

use super::captions::{CaptionTrack, ass_colour, ass_text, ass_time, caption_look, under_share};
use super::extras::{Extras, MARK_ROOM};
use super::frames::FrameSize;
use super::render::{Framing, RenderPlan};

/// A clip's credit letters, as a share of the frame's short side.
const CORNER_TEXT: f64 = 0.026;
/// Space kept around a clip's credit, as a share of the short side.
const CORNER_MARGIN: f64 = 0.035;
/// A source's letters, as a share of the short side.
const SOURCE_TEXT: f64 = 0.045;
/// How far the band of a clip's credit or a source reaches past its letters,
/// as a share of the short side.
const SOURCE_PAD: f64 = 0.008;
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

/// An opening line's letters beside two windows, the largest it has the room
/// for on [`TWO_LINES`].
const OPENING_TEXTS_BETWEEN: [f64; 4] = [0.055, 0.05, 0.046, 0.042];
const TWO_LINES: usize = 2;
/// How much of the upper window is under the chin of the person in it.
const UNDER_THE_CHIN: f64 = 0.32;
/// How wide a letter of the font is, on average and a little over, as a
/// share of its size.
const LETTER: f64 = 0.4;
/// The room between two of the texts there, as a share of the short side.
const BETWEEN_GAP: f64 = 0.012;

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
    /// An opening line (#713, #863): large, in the middle of the width, under
    /// where a source is named.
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

/// Where two windows one above the other meet for a while, and which side of
/// it a highlight's text goes on (#717).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Meeting {
    /// How far down, as a share of the height.
    middle: f64,
    above: bool,
    /// What the captions on it take on each side, as a share of the short
    /// side.
    captions: f64,
    /// They are in two languages.
    two_languages: bool,
}

/// What the captions of `track` take on each side of their middle, as a
/// share of the short side: a row of them, and one of the other language
/// where they have it.
fn half_of_captions(track: &CaptionTrack) -> f64 {
    let look = caption_look(track.style);
    let rows = if in_two_languages(track) {
        1.0 + under_share(track.style)
    } else {
        1.0
    };
    f64::from(look.size * rows) / 2.0 + look.band.map_or(0.0, |(.., pad)| f64::from(pad))
}

fn in_two_languages(track: &CaptionTrack) -> bool {
    track.lines.iter().any(|line| line.under.is_some())
}

/// The stretches of `plan` with the same meeting, each up to its end.
fn meetings(plan: &RenderPlan) -> Vec<(Duration, Option<Meeting>)> {
    let track = (plan.captions.as_ref()).filter(|track| !track.lines.is_empty());
    let captions = track.map_or(0.0, half_of_captions);
    let two_languages = track.is_some_and(in_two_languages);
    let mut end = Duration::ZERO;
    let mut stretches: Vec<(Duration, Option<Meeting>)> = Vec::new();
    for clip in &plan.video {
        end += clip.duration;
        let meeting = match clip.framing {
            Framing::Stacked {
                top_share,
                text_above,
                ..
            } => Some(Meeting {
                middle: f64::from(top_share),
                above: text_above,
                captions,
                two_languages,
            }),
            _ => None,
        };
        let until = end.saturating_sub(plan.skipped);
        match stretches.last_mut() {
            Some(last) if last.1 == meeting => last.0 = until,
            _ => stretches.push((until, meeting)),
        }
    }
    stretches
}

/// The ASS script drawing what `plan` writes over its picture beside the
/// captions.
pub(super) fn plan_script(plan: &RenderPlan, size: FrameSize) -> String {
    script_over(&plan.credits, &plan.extras, size, &meetings(plan))
}

#[cfg(test)]
fn script(credits: &[CreditText], extras: &Extras, size: FrameSize) -> String {
    script_over(credits, extras, size, &[])
}

/// `credit` in the parts of its time that have one meeting each.
fn parts(
    credit: &CreditText,
    meetings: &[(Duration, Option<Meeting>)],
) -> Vec<(Duration, Duration, Option<Meeting>)> {
    let (mut from, end) = (credit.at, credit.at + credit.duration);
    if matches!(credit.place, CreditPlace::Page | CreditPlace::Corner) {
        return vec![(from, end, None)];
    }
    let mut parts = Vec::new();
    for (until, meeting) in meetings {
        if *until > from && from < end {
            let to = end.min(*until);
            parts.push((from, to, *meeting));
            from = to;
        }
    }
    if from < end {
        parts.push((from, end, None));
    }
    parts
}

/// How many lines `lines` take in letters of `text` (a share of the short
/// side), over `room` (a share of it too).
fn rows(lines: &[String], text: f64, room: f64) -> usize {
    let row = (room / (text * LETTER)).floor().max(1.0) as usize;
    lines
        .iter()
        .map(|line| line.chars().count().div_ceil(row).max(1))
        .sum()
}

/// Whether a clip's credit in the corner, over more than one row, shows at
/// any time `credit` does.
fn meets_a_corner(credit: &CreditText, credits: &[CreditText], size: FrameSize) -> bool {
    let room = f64::from(size.width) / f64::from(size.width.min(size.height));
    credits.iter().any(|corner| {
        corner.place == CreditPlace::Corner
            && corner.at < credit.at + credit.duration
            && credit.at < corner.at + corner.duration
            && rows(&corner.lines, CORNER_TEXT, room - 2.0 * CORNER_MARGIN) > 1
    })
}

/// The tags that put `credit` beside `meeting`: the source next to the
/// captions, where it stays when the opening line goes, and the opening line
/// past it.
fn beside(
    credit: &CreditText,
    meeting: Meeting,
    source: Option<&CreditText>,
    size: FrameSize,
) -> String {
    let (width, height) = (f64::from(size.width), f64::from(size.height));
    let short = width.min(height);
    let source_room = width / short - 2.0 * SOURCE_SIDE;
    let source_rows = |source: &CreditText| {
        rows(&source.lines, SOURCE_TEXT, source_room) as f64 * SOURCE_TEXT + 2.0 * SOURCE_PAD
    };
    let mut away = meeting.captions + BETWEEN_GAP;
    let mut tags = String::new();
    if credit.place == CreditPlace::Source {
        away += SOURCE_PAD;
    } else {
        away += source.map_or(0.0, |source| source_rows(source) + BETWEEN_GAP) + OPENING_PAD;
        let room = width / short * (1.0 - 2.0 * OPENING_SIDE);
        // Captions in two languages push it towards the upper person's face,
        // when it goes on that side.
        let clears = |text: f64, rows: usize| {
            let taken = away + rows as f64 * text + OPENING_PAD;
            !(meeting.two_languages && meeting.above)
                || taken * short <= meeting.middle * height * UNDER_THE_CHIN
        };
        let text = (OPENING_TEXTS_BETWEEN.into_iter())
            .find(|text| {
                let rows = rows(&credit.lines, *text, room);
                rows <= TWO_LINES && clears(*text, rows)
            })
            .unwrap_or(OPENING_TEXTS_BETWEEN[3]);
        tags = format!("\\fs{}", (text * short).round());
    }
    let (align, y) = match meeting.above {
        true => (2, meeting.middle * height - away * short),
        false => (8, meeting.middle * height + away * short),
    };
    let x = (width / 2.0).round();
    format!("{{\\an{align}\\pos({x},{}){tags}}}", y.round())
}

/// The ASS script drawing `credits`, and the bar and the card of `extras`,
/// on frames of `size`.
fn script_over(
    credits: &[CreditText],
    extras: &Extras,
    size: FrameSize,
    meetings: &[(Duration, Option<Meeting>)],
) -> String {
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
        pad = px(SOURCE_PAD),
    );
    for credit in credits {
        if credit.lines.is_empty() {
            continue;
        }
        let style = match credit.place {
            CreditPlace::Page => "Page",
            CreditPlace::Corner => "Corner",
            CreditPlace::Source => "Source",
            CreditPlace::Opening => "Opening",
            // In a wide frame a clip's credit of two rows comes down to it
            // (#863): it then starts lower for its whole time.
            CreditPlace::OpeningAlone
                if !upright(size) && meets_a_corner(credit, credits, size) =>
            {
                "Opening"
            }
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
        // An opening line keeps the source's room when the source goes.
        let source = (credits.iter())
            .find(|source| source.place == CreditPlace::Source)
            .filter(|_| credit.place == CreditPlace::Opening);
        for (from, to, meeting) in parts(credit, meetings) {
            let (from, to) = (ass_time(from), ass_time(to));
            if from == to {
                continue;
            }
            let spot = meeting.map_or(String::new(), |meeting| {
                beside(credit, meeting, source, size)
            });
            script.push_str(&format!(
                "Dialogue: 0,{from},{to},{style},,0,0,0,,{clip}{spot}{text}\n"
            ));
        }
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
    fn an_opening_line_in_a_wide_frame_goes_under_a_clips_credit_of_two_rows() {
        let style = |corner: Vec<String>, at: u64, size: FrameSize| {
            let credits = [
                credit(CreditPlace::OpeningAlone, 0, 3),
                CreditText {
                    lines: corner,
                    ..credit(CreditPlace::Corner, at, 2)
                },
            ];
            let script = script(&credits, &Extras::default(), size);
            let line = script.lines().find(|line| line.contains(",0:00:03.00,"));
            line.unwrap().split(',').nth(3).unwrap().to_owned()
        };
        let one = || vec!["Launch · NASA".to_owned()];
        let two = || vec!["Launch · NASA".to_owned(), "Dish · ESA".to_owned()];
        let (wide, upright) = (FrameSize::new(1920, 1080), FrameSize::new(1080, 1920));
        assert_eq!(style(one(), 1, wide), "OpeningAlone");
        assert_eq!(style(two(), 1, wide), "Opening");
        assert_eq!(style(vec!["a".repeat(200)], 1, wide), "Opening");
        assert_eq!(style(two(), 3, wide), "OpeningAlone", "after it is gone");
        assert_eq!(style(two(), 1, upright), "OpeningAlone");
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

    #[test]
    fn a_highlights_text_goes_beside_the_line_between_two_windows_and_back() {
        let clip = |stacked: Option<bool>| super::super::VideoClip {
            source: super::super::ClipSource::Black,
            start: Duration::ZERO,
            duration: Duration::from_secs(2),
            framing: stacked.map_or(Framing::Fit, |text_above| Framing::Stacked {
                top_share: 0.5,
                top: super::super::Pane::Whole,
                bottom: super::super::Pane::Whole,
                text_above,
            }),
            transition: None,
            motion: None,
            depth: None,
            slowed: None,
            offset: Duration::ZERO,
            last_frame: None,
            finish: bardo_domain::Finish::None,
        };
        let line = |place| CreditText {
            lines: vec!["And everybody in the room stood up".into()],
            ..credit(place, 0, 6)
        };
        let script = plan_script(
            &RenderPlan {
                video: vec![clip(Some(true)), clip(Some(false)), clip(None)],
                audio: Vec::new(),
                captions: None,
                credits: vec![line(CreditPlace::Source), line(CreditPlace::Opening)],
                extras: Extras::default(),
                skipped: Duration::ZERO,
            },
            FrameSize::new(1080, 1920),
        );
        let events: Vec<&str> = (script.lines())
            .filter_map(|line| line.strip_prefix("Dialogue: 0,"))
            .map(|line| line.split("And").next().unwrap())
            .collect();
        // 13 px of room and 9 of band to the source; one row of it, 49 px,
        // its bands, room again and the 19 of the opening line's band.
        assert_eq!(
            events,
            [
                "0:00:00.00,0:00:02.00,Source,,0,0,0,,{\\an2\\pos(540,938)}",
                "0:00:02.00,0:00:04.00,Source,,0,0,0,,{\\an8\\pos(540,982)}",
                "0:00:04.00,0:00:06.00,Source,,0,0,0,,",
                "0:00:00.00,0:00:02.00,Opening,,0,0,0,,{\\an2\\pos(540,849)\\fs59}",
                "0:00:02.00,0:00:04.00,Opening,,0,0,0,,{\\an8\\pos(540,1071)\\fs59}",
                "0:00:04.00,0:00:06.00,Opening,,0,0,0,,",
            ]
        );
    }

    #[test]
    fn an_opening_line_under_the_meeting_keeps_its_size_in_two_languages() {
        let size = FrameSize::new(1080, 1920);
        let opening = CreditText {
            lines: vec!["And everybody stood up".into()],
            ..credit(CreditPlace::Opening, 0, 3)
        };
        let tags = |above, two_languages| {
            let meeting = Meeting {
                middle: 0.4,
                above,
                captions: 0.07,
                two_languages,
            };
            let tags = beside(&opening, meeting, None, size);
            tags.split("\\fs").nth(1).unwrap().to_owned()
        };
        assert_eq!(tags(false, true), tags(false, false));
    }

    #[test]
    fn what_goes_over_two_people_stays_under_the_upper_ones_chin() {
        // A face is a quarter to a third of a window's height, its middle at
        // two fifths of it: in half of an upright frame the chin is over 34%.
        let size = FrameSize::new(1080, 1920);
        let source = CreditText {
            lines: vec!["Video: The Night Sky Live Channel".into()],
            ..credit(CreditPlace::Source, 0, 5)
        };
        // Captions in one language, and in two in every style.
        let two = bardo_domain::CaptionStyle::ALL.map(|style| {
            half_of_captions(&CaptionTrack {
                style,
                highlight: bardo_domain::CaptionHighlight::Off,
                lines: vec![super::super::CaptionLine {
                    text: "The lamp".into(),
                    under: Some("O farol".into()),
                    at: Duration::ZERO,
                    duration: Duration::from_secs(1),
                    words: Vec::new(),
                    middle: Some(0.5),
                }],
            })
        });
        for (letters, captions) in [10, 40, 62, 90]
            .into_iter()
            .flat_map(|letters| [0.05, two[0], two[1], two[2]].map(|half| (letters, half)))
        {
            let meeting = Meeting {
                middle: 0.5,
                above: true,
                captions,
                two_languages: captions != 0.05,
            };
            let opening = CreditText {
                lines: vec!["a".repeat(letters)],
                ..credit(CreditPlace::Opening, 0, 3)
            };
            let tags = beside(&opening, meeting, Some(&source), size);
            let number = |from: &str| -> f64 {
                let rest = tags.split(from).nth(1).unwrap();
                let end = rest.find([')', '}']).unwrap();
                rest[..end].parse().unwrap()
            };
            let (foot, text) = (number("pos(540,"), number("\\fs"));
            let rows = match meeting.two_languages {
                true => rows(&opening.lines, text / 1080.0, 1.0 - 2.0 * OPENING_SIDE),
                false => TWO_LINES,
            };
            let top = foot - rows as f64 * text - OPENING_PAD * 1080.0;
            assert!(
                top > 0.34 * 1920.0,
                "{letters}, {captions}: {top} in {tags}"
            );
        }
    }
}
