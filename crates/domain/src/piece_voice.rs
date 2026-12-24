//! The voice of a highlight (#714, `docs/spec/highlights.md`, *Sound*): the
//! same speech cleaned of what is around it, or said in a narrator's voice,
//! for everyone or for one of the people heard.
//!
//! What comes of it is another voice file for the piece, as long as the one
//! it was cut with and with every word where it was: the cut and the
//! captions do not know which one plays. The one it was cut with always
//! stays, so going back costs nothing.
//!
//! A provider is sent what the cut plays and nothing else: the seconds a
//! piece has to spare are not paid for until the cut reaches into them.

use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::{
    GenerationPresets, HeardWord, HighlightPiece, HighlightPieceId, PersonaId, Provider, ReadWord,
    SourceRange, VideoProjectId, VoiceRef, audio_parts,
};

uuid_id!(
    /// Identifies a voice made for a piece.
    PieceVoiceId
);

/// What goes with a stretch on each side of it, so a clip lengthened by a
/// few frames is still all of one voice.
pub const VOICE_MARGIN: Duration = Duration::from_millis(500);
/// The silence between two stretches sent as one part: enough for neither
/// to run into the other.
pub const VOICE_GAP: Duration = Duration::from_millis(300);
/// Words of one person this close are one stretch, when nobody else speaks
/// between them.
const SAME_BREATH: Duration = Duration::from_millis(700);
/// What is taken before and after someone's words: a voice starts before
/// its word is heard and rings after it.
const BREATH: Duration = Duration::from_millis(80);
/// A stretch shorter than this holds no word.
const SHORTEST: Duration = Duration::from_millis(120);
/// Less than this left out by a voice is no part of the cut anyone hears.
const UNHEARD: Duration = Duration::from_millis(60);

/// What is done to the voice of a highlight.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum VoiceTreatment {
    /// It plays as it was filmed.
    #[default]
    AsFilmed,
    /// The music, the noise and the room around it go.
    Clean,
    /// It is said in a narrator's voice.
    Change,
}

impl VoiceTreatment {
    pub const ALL: [VoiceTreatment; 3] = [
        VoiceTreatment::AsFilmed,
        VoiceTreatment::Clean,
        VoiceTreatment::Change,
    ];

    pub fn code(self) -> &'static str {
        match self {
            VoiceTreatment::AsFilmed => "as_filmed",
            VoiceTreatment::Clean => "clean",
            VoiceTreatment::Change => "change",
        }
    }

    pub fn from_code_or_default(code: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|treatment| treatment.code() == code)
            .unwrap_or_default()
    }
}

/// What the user asks of the voice.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VoiceChoice {
    pub treatment: VoiceTreatment,
    /// Whose voice it becomes, when it is changed.
    pub narrator: Option<PersonaId>,
    /// The one person it is done to; `None` for everyone. A number of the
    /// source's reading: it means nothing in another source.
    pub speaker: Option<u32>,
}

/// The narrator a voice is changed into, as they were when it was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewVoice {
    pub narrator: String,
    pub voice: VoiceRef,
    pub presets: GenerationPresets,
}

/// What to do to the voice of a piece, with everything it takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceOrder {
    /// `None` cleans it.
    pub change: Option<NewVoice>,
    /// The one person it is done to; `None` for everyone.
    pub speaker: Option<u32>,
}

impl VoiceOrder {
    pub fn treatment(&self) -> VoiceTreatment {
        match self.change {
            Some(_) => VoiceTreatment::Change,
            None => VoiceTreatment::Clean,
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(&StoredOrder {
            speaker: self.speaker,
            change: self.change.as_ref().map(|new| StoredVoice {
                narrator: new.narrator.clone(),
                provider: new.voice.provider().code().to_owned(),
                voice: new.voice.id().to_owned(),
                voice_name: new.voice.name().to_owned(),
                stability: new.presets.stability,
                similarity: new.presets.similarity,
                style: new.presets.style,
            }),
        })
        .expect("an order becomes JSON")
    }

    /// The order stored as `json`; `None` for one that does not read.
    pub fn from_json(json: &str) -> Option<Self> {
        let stored: StoredOrder = serde_json::from_str(json).ok()?;
        let change = match stored.change {
            Some(new) => {
                let provider: Provider = new.provider.parse().ok()?;
                Some(NewVoice {
                    voice: VoiceRef::new(provider, &new.voice, &new.voice_name).ok()?,
                    narrator: new.narrator,
                    presets: GenerationPresets {
                        stability: new.stability.min(100),
                        similarity: new.similarity.min(100),
                        style: new.style.min(100),
                        ..GenerationPresets::default()
                    },
                })
            }
            None => None,
        };
        Some(Self {
            change,
            speaker: stored.speaker,
        })
    }
}

/// An order as stored. A narrator's speed is not among it: it would move
/// the words.
#[derive(Serialize, Deserialize)]
struct StoredOrder {
    #[serde(default)]
    speaker: Option<u32>,
    #[serde(default)]
    change: Option<StoredVoice>,
}

#[derive(Serialize, Deserialize)]
struct StoredVoice {
    narrator: String,
    provider: String,
    voice: String,
    voice_name: String,
    stability: u8,
    similarity: u8,
    style: u8,
}

/// A voice made for a piece: a file that can take the place of the one it
/// was cut with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PieceVoice {
    pub id: PieceVoiceId,
    pub piece: HighlightPieceId,
    pub project: VideoProjectId,
    pub order: VoiceOrder,
    /// In the video's folder, as long as the piece.
    pub file: String,
    /// The model that made it, as its provider names it.
    pub model: String,
    /// What of the piece was looked at for it: outside, the voice is as it
    /// was filmed.
    pub covered: Vec<SourceRange>,
    pub made_at: SystemTime,
}

impl PieceVoice {
    /// The stretches of `played` this voice does not have and should: said
    /// by whom it is for, and never sent.
    pub fn missing(&self, piece: &HighlightPiece, played: &[SourceRange]) -> Vec<SourceRange> {
        without(played, &self.covered)
            .into_iter()
            .filter(|range| {
                range.length() > UNHEARD
                    && !voice_spans(&piece.words, self.order.speaker, &[*range]).is_empty()
            })
            .map(|range| with_margin(range, piece.length))
            .collect()
    }
}

/// `range` with [`VOICE_MARGIN`] on each side, inside a piece of `length`.
pub fn with_margin(range: SourceRange, length: Duration) -> SourceRange {
    SourceRange {
        start: range.start.saturating_sub(VOICE_MARGIN),
        end: (range.end + VOICE_MARGIN).min(length),
    }
}

/// `ranges` in order, those that touch as one.
pub fn joined(ranges: &[SourceRange]) -> Vec<SourceRange> {
    let mut ranges: Vec<SourceRange> = ranges
        .iter()
        .copied()
        .filter(|range| range.start < range.end)
        .collect();
    ranges.sort_by_key(|range| range.start);
    let mut joined: Vec<SourceRange> = Vec::new();
    for range in ranges {
        match joined.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => joined.push(range),
        }
    }
    joined
}

/// What of `ranges` is in none of `taken`.
fn without(ranges: &[SourceRange], taken: &[SourceRange]) -> Vec<SourceRange> {
    let taken = joined(taken);
    let mut left = Vec::new();
    for range in joined(ranges) {
        let mut start = range.start;
        for hole in &taken {
            if hole.end <= start {
                continue;
            }
            if hole.start >= range.end {
                break;
            }
            if hole.start > start {
                left.push(SourceRange {
                    start,
                    end: hole.start,
                });
            }
            start = hole.end;
        }
        if start < range.end {
            left.push(SourceRange {
                start,
                end: range.end,
            });
        }
    }
    left
}

/// The stretches of a piece a voice is made of, inside `ranges`: all of
/// them for everyone; for one `speaker`, where they speak and nobody else
/// does, so what the others say is never sent and never touched.
pub fn voice_spans(
    words: &[ReadWord],
    speaker: Option<u32>,
    ranges: &[SourceRange],
) -> Vec<SourceRange> {
    let ranges = joined(ranges);
    let Some(speaker) = speaker else {
        return ranges;
    };
    let said = |word: &ReadWord| SourceRange {
        start: word.start,
        end: word.end,
    };
    let (theirs, others): (Vec<&ReadWord>, Vec<&ReadWord>) =
        words.iter().partition(|word| word.speaker == Some(speaker));
    let mut runs: Vec<SourceRange> = Vec::new();
    for word in joined(&theirs.into_iter().map(said).collect::<Vec<_>>()) {
        match runs.last_mut() {
            Some(run)
                if word.start - run.end <= SAME_BREATH
                    && !others
                        .iter()
                        .any(|other| other.start < word.start && other.end > run.end) =>
            {
                run.end = word.end;
            }
            _ => runs.push(word),
        }
    }
    for run in &mut runs {
        run.start = run.start.saturating_sub(BREATH);
        run.end += BREATH;
    }
    let alone = without(&runs, &others.into_iter().map(said).collect::<Vec<_>>());
    let mut spans = Vec::new();
    for range in &ranges {
        for run in &alone {
            let span = SourceRange {
                start: run.start.max(range.start),
                end: run.end.min(range.end),
            };
            if span.start + SHORTEST <= span.end {
                spans.push(span);
            }
        }
    }
    spans
}

/// What a provider is sent at once: stretches of the piece one after the
/// other, with [`VOICE_GAP`] of silence between them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoicePart {
    pub spans: Vec<SourceRange>,
}

impl VoicePart {
    /// Where each stretch starts in the part.
    pub fn places(&self) -> Vec<(Duration, SourceRange)> {
        let mut at = Duration::ZERO;
        self.spans
            .iter()
            .map(|span| {
                let place = (at, *span);
                at += span.length() + VOICE_GAP;
                place
            })
            .collect()
    }

    pub fn length(&self) -> Duration {
        self.places()
            .last()
            .map_or(Duration::ZERO, |(at, span)| *at + span.length())
    }
}

/// `spans` in parts of at most `max`: a stretch longer than that is cut at
/// the longest pause it has, as a capture's sound is, and short ones share
/// a part.
pub fn voice_parts(spans: &[SourceRange], words: &[ReadWord], max: Duration) -> Vec<VoicePart> {
    let mut parts: Vec<VoicePart> = Vec::new();
    for span in spans {
        let heard: Vec<HeardWord> = words
            .iter()
            .filter(|word| word.start >= span.start && word.end <= span.end)
            .map(|word| HeardWord {
                text: word.text.clone(),
                start: word.start - span.start,
                end: word.end - span.start,
            })
            .collect();
        for part in audio_parts(span.length(), &heard, max) {
            let piece = SourceRange {
                start: span.start + part.start,
                end: span.start + part.end,
            };
            match parts.last_mut() {
                Some(last) if last.length() + VOICE_GAP + piece.length() <= max => {
                    last.spans.push(piece);
                }
                _ => parts.push(VoicePart { spans: vec![piece] }),
            }
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ProfileId, highlight_piece::tests::word};

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn range(start: u64, end: u64) -> SourceRange {
        SourceRange {
            start: ms(start),
            end: ms(end),
        }
    }

    fn by(speaker: u32, start: u64, end: u64) -> ReadWord {
        ReadWord {
            speaker: Some(speaker),
            ..word("word", start, end)
        }
    }

    #[test]
    fn everyone_is_the_whole_stretch_and_one_person_where_they_alone_speak() {
        let words = [
            by(0, 1_000, 1_400),
            by(0, 1_800, 2_200),
            by(1, 2_250, 3_000),
            by(0, 3_100, 3_400),
            // A long silence after it.
            by(0, 6_000, 6_500),
            word("unknown", 7_000, 7_400),
        ];
        let all = [range(500, 9_000)];
        assert_eq!(voice_spans(&words, None, &all), all);
        assert_eq!(
            voice_spans(&words, Some(0), &all),
            [range(920, 2_250), range(3_020, 3_480), range(5_920, 6_580)]
        );
        assert_eq!(voice_spans(&words, Some(1), &all), [range(2_200, 3_080)]);
        assert!(voice_spans(&words, Some(7), &all).is_empty());
        // Only inside what is asked.
        assert_eq!(
            voice_spans(&words, Some(0), &[range(2_000, 3_200)]),
            [range(2_000, 2_250), range(3_020, 3_200)]
        );
    }

    #[test]
    fn who_talks_over_someone_keeps_their_words_as_filmed() {
        let words = [by(0, 1_000, 3_000), by(1, 1_900, 2_200)];
        let spans = voice_spans(&words, Some(0), &[range(0, 5_000)]);
        assert_eq!(spans, [range(920, 1_900), range(2_200, 3_080)]);
    }

    #[test]
    fn parts_stay_under_the_providers_longest_and_know_where_each_stretch_is() {
        let words = [
            word("a", 0, 4_000),
            // The longest pause of the second half.
            word("b", 7_000, 9_000),
            word("c", 9_200, 14_000),
        ];
        let parts = voice_parts(&[range(0, 14_000)], &words, ms(10_000));
        assert_eq!(
            parts,
            [
                VoicePart {
                    spans: vec![range(0, 5_500)]
                },
                VoicePart {
                    spans: vec![range(5_500, 14_000)]
                }
            ]
        );
        let short = [range(0, 2_000), range(5_000, 8_000), range(9_000, 14_000)];
        let parts = voice_parts(&short, &[], ms(6_000));
        assert_eq!(parts.len(), 2);
        assert_eq!(
            parts[0].places(),
            [(ms(0), short[0]), (ms(2_300), short[1])]
        );
        assert_eq!(parts[0].length(), ms(5_300));
        for (spans, max) in [(&short[..], 700), (&short[..], 6_000)] {
            let parts = voice_parts(spans, &[], ms(max));
            assert!(parts.iter().all(|part| part.length() <= ms(max)));
            let sent: Vec<_> = parts.iter().flat_map(|part| part.spans.clone()).collect();
            assert_eq!(joined(&sent), spans, "nothing left out");
        }
    }

    fn piece(words: Vec<ReadWord>) -> HighlightPiece {
        HighlightPiece {
            id: HighlightPieceId::new(),
            project: VideoProjectId::new(),
            owner: ProfileId::new(),
            picture: "piece-a.mp4".into(),
            voice: "piece-a.flac".into(),
            from: Duration::ZERO,
            length: ms(60_000),
            stretch: range(20_000, 40_000),
            words,
            strongest: None,
            strong: Vec::new(),
            sounds: Vec::new(),
            made_at: SystemTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn a_cut_that_plays_more_than_was_sent_misses_only_that() {
        let piece = piece(vec![by(0, 21_000, 39_000), by(1, 45_000, 46_000)]);
        let mut voice = PieceVoice {
            id: PieceVoiceId::new(),
            piece: piece.id,
            project: piece.project,
            order: VoiceOrder {
                change: None,
                speaker: None,
            },
            file: "v.flac".into(),
            model: "m".into(),
            covered: vec![with_margin(piece.stretch, piece.length)],
            made_at: SystemTime::UNIX_EPOCH,
        };
        assert!(voice.missing(&piece, &[piece.stretch]).is_empty());
        assert!(voice.missing(&piece, &[range(19_600, 40_400)]).is_empty());
        assert_eq!(
            voice.missing(&piece, &[range(20_000, 50_000)]),
            [range(40_000, 50_500)]
        );
        // One for somebody who says nothing there misses nothing.
        voice.order.speaker = Some(0);
        assert!(voice.missing(&piece, &[range(20_000, 50_000)]).is_empty());
    }

    #[test]
    fn an_order_keeps_everything_but_a_speed() {
        let order = VoiceOrder {
            change: Some(NewVoice {
                narrator: "Ana".into(),
                voice: VoiceRef::new(Provider::ElevenLabs, "abc123", "Rachel").unwrap(),
                presets: GenerationPresets {
                    stability: 40,
                    similarity: 80,
                    style: 10,
                    speed: 120,
                },
            }),
            speaker: Some(2),
        };
        let read = VoiceOrder::from_json(&order.to_json()).unwrap();
        assert_eq!(read.treatment(), VoiceTreatment::Change);
        assert_eq!(read.speaker, Some(2));
        let new = read.change.unwrap();
        assert_eq!((new.presets.stability, new.presets.speed), (40, 100));
        let clean = VoiceOrder {
            change: None,
            speaker: None,
        };
        assert_eq!(VoiceOrder::from_json(&clean.to_json()), Some(clean));
        assert_eq!(VoiceOrder::from_json("?"), None);
        for treatment in VoiceTreatment::ALL {
            assert_eq!(
                VoiceTreatment::from_code_or_default(treatment.code()),
                treatment
            );
        }
    }
}
