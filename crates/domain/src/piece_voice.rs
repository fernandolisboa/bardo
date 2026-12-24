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

use crate::caption::shared_time;
use crate::{
    ContentLanguage, GenerationPresets, HeardWord, HighlightPiece, HighlightPieceId, PersonaId,
    Provider, ReadWord, SourceRange, VideoProjectId, VoiceRef, audio_parts,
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
    /// It is said in another language, each person in a voice like their
    /// own (#718).
    Dub,
}

impl VoiceTreatment {
    pub const ALL: [VoiceTreatment; 4] = [
        VoiceTreatment::AsFilmed,
        VoiceTreatment::Clean,
        VoiceTreatment::Change,
        VoiceTreatment::Dub,
    ];

    pub fn code(self) -> &'static str {
        match self {
            VoiceTreatment::AsFilmed => "as_filmed",
            VoiceTreatment::Clean => "clean",
            VoiceTreatment::Change => "change",
            VoiceTreatment::Dub => "dub",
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
    /// The language it is dubbed into, when it is.
    pub language: ContentLanguage,
}

impl VoiceChoice {
    /// The language it is dubbed into, when that is what is asked.
    pub fn dub(&self) -> Option<ContentLanguage> {
        (self.treatment == VoiceTreatment::Dub).then_some(self.language)
    }
}

/// A dub (#718): said for everyone, because a dub of one person leaves two
/// languages in one conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DubOrder {
    pub language: ContentLanguage,
    /// The covered words that are said in it, silent before it is sent: a
    /// tone laid over the dub would miss them.
    pub masked: Vec<String>,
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
    /// `None` cleans it, or dubs it.
    pub change: Option<NewVoice>,
    /// The one person it is done to; `None` for everyone.
    pub speaker: Option<u32>,
    pub dub: Option<DubOrder>,
}

impl VoiceOrder {
    pub fn treatment(&self) -> VoiceTreatment {
        match (&self.dub, &self.change) {
            (Some(_), _) => VoiceTreatment::Dub,
            (None, Some(_)) => VoiceTreatment::Change,
            (None, None) => VoiceTreatment::Clean,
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
            dub: self.dub.as_ref().map(|dub| StoredDub {
                language: dub.language.code().to_owned(),
                masked: dub.masked.clone(),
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
        let dub = match stored.dub {
            Some(dub) => Some(DubOrder {
                language: dub.language.parse().ok()?,
                masked: dub.masked,
            }),
            None => None,
        };
        Some(Self {
            change,
            speaker: stored.speaker,
            dub,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dub: Option<StoredDub>,
}

#[derive(Serialize, Deserialize)]
struct StoredDub {
    language: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    masked: Vec<String>,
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
    /// What a dub says, in the piece's time; empty for any other voice.
    pub said: Vec<ReadWord>,
    pub made_at: SystemTime,
}

/// The dub a piece plays (#718).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dub {
    pub language: ContentLanguage,
    /// What of the piece it says: outside, the voice is as it was filmed.
    pub covered: Vec<SourceRange>,
    /// What it says, in the piece's time.
    pub words: Vec<ReadWord>,
}

impl PieceVoice {
    /// The dub it is, when it is one.
    pub fn dub(&self) -> Option<Dub> {
        Some(Dub {
            language: self.order.dub.as_ref()?.language,
            covered: self.covered.clone(),
            words: self.said.clone(),
        })
    }

    /// The stretches of `played` this voice does not have and should: said
    /// by whom it is for, and never sent.
    pub fn missing(&self, piece: &HighlightPiece, played: &[SourceRange]) -> Vec<SourceRange> {
        if self.order.dub.is_some() {
            return with_words(&without(played, &self.covered), &piece.words);
        }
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

/// Those of `ranges` something is said in: a dub of a silence is nothing.
fn with_words(ranges: &[SourceRange], words: &[ReadWord]) -> Vec<SourceRange> {
    ranges
        .iter()
        .copied()
        .filter(|range| {
            words.iter().any(|word| {
                let middle = word.start + word.end.saturating_sub(word.start) / 2;
                range.start <= middle && middle < range.end
            })
        })
        .collect()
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
/// other, with a silence between them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoicePart {
    pub spans: Vec<SourceRange>,
    pub gap: Duration,
}

impl VoicePart {
    /// Where each stretch starts in the part.
    pub fn places(&self) -> Vec<(Duration, SourceRange)> {
        let mut at = Duration::ZERO;
        self.spans
            .iter()
            .map(|span| {
                let place = (at, *span);
                at += span.length() + self.gap;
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
                _ => parts.push(VoicePart {
                    spans: vec![piece],
                    gap: VOICE_GAP,
                }),
            }
        }
    }
    parts
}

/// What is sent to be dubbed of a piece (#718): what the cut plays of
/// `ranges`, run together as the cut runs it, so a dub never says a word
/// where the cut goes on without it. Nothing where nothing is said.
pub fn dub_part(ranges: &[SourceRange], words: &[ReadWord]) -> Option<VoicePart> {
    let spans = joined(ranges);
    (!with_words(&spans, words).is_empty()).then_some(VoicePart {
        spans,
        gap: Duration::ZERO,
    })
}

/// A line of a dub as its provider times it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DubbedLine {
    pub text: String,
    pub start: Duration,
    pub end: Duration,
}

/// The words of `lines`, timed in `part`, in the times of its piece. A
/// provider times lines, so each word gets its share of its line's time.
pub fn dubbed_words(lines: &[DubbedLine], part: &VoicePart) -> Vec<ReadWord> {
    let places = part.places();
    let in_piece = |time: Duration| {
        let (at, span) = (places.iter().rev())
            .find(|(at, _)| *at <= time)
            .or(places.first())?;
        Some((span.start + time.saturating_sub(*at)).min(span.end))
    };
    let mut said = Vec::new();
    for line in lines {
        let words: Vec<&str> = line.text.split_whitespace().collect();
        let starts = shared_time(&words, line.start, line.end);
        for (index, word) in words.iter().enumerate() {
            let end = starts.get(index + 1).copied().unwrap_or(line.end);
            if let (Some(start), Some(end)) = (in_piece(starts[index]), in_piece(end)) {
                said.push(ReadWord {
                    text: (*word).to_owned(),
                    start,
                    end: end.max(start),
                    speaker: None,
                });
            }
        }
    }
    said
}

/// Those of `masked` that are said in `words`, for a dub to be made without
/// them.
pub fn masks_said(words: &[ReadWord], masked: &[String]) -> Vec<String> {
    masked
        .iter()
        .filter(|mask| {
            crate::word_list::masked_words(words, std::slice::from_ref(mask)).contains(&true)
        })
        .cloned()
        .collect()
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
                    spans: vec![range(0, 5_500)],
                    gap: VOICE_GAP,
                },
                VoicePart {
                    spans: vec![range(5_500, 14_000)],
                    gap: VOICE_GAP,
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
            dub: None,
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
                dub: None,
            },
            file: "v.flac".into(),
            model: "m".into(),
            covered: vec![with_margin(piece.stretch, piece.length)],
            said: Vec::new(),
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
            dub: None,
        };
        let read = VoiceOrder::from_json(&order.to_json()).unwrap();
        assert_eq!(read.treatment(), VoiceTreatment::Change);
        assert_eq!(read.speaker, Some(2));
        let new = read.change.unwrap();
        assert_eq!((new.presets.stability, new.presets.speed), (40, 100));
        let clean = VoiceOrder {
            change: None,
            speaker: None,
            dub: None,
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

    #[test]
    fn a_dub_is_made_of_what_the_cut_plays_run_together() {
        let words = [word("Ten", 10_000, 10_300), word("words", 12_000, 12_400)];
        let ranges = [range(12_000, 13_000), range(10_000, 11_000)];
        let part = dub_part(&ranges, &words).unwrap();
        assert_eq!(part.length(), ms(2_000));
        assert_eq!(part.places()[1], (ms(1_000), range(12_000, 13_000)));
        assert_eq!(dub_part(&[range(0, 9_000)], &words), None);
        // A line over the join is said on both sides of it.
        let line = DubbedLine {
            text: "Dez palavras".into(),
            start: ms(0),
            end: ms(1_650),
        };
        let said = dubbed_words(&[line], &part);
        let times: Vec<_> = said
            .iter()
            .map(|word| (word.text.as_str(), word.start, word.end))
            .collect();
        assert_eq!(
            times,
            [
                ("Dez", ms(10_000), ms(10_450)),
                ("palavras", ms(10_450), ms(12_650))
            ]
        );
    }

    #[test]
    fn a_dub_misses_only_where_something_is_said() {
        let piece = piece(vec![word("a", 21_000, 39_000), word("b", 45_000, 46_000)]);
        let order = VoiceOrder {
            change: None,
            speaker: None,
            dub: Some(DubOrder {
                language: ContentLanguage::Portuguese,
                masked: vec!["damn".into()],
            }),
        };
        assert_eq!(VoiceOrder::from_json(&order.to_json()), Some(order.clone()));
        assert_eq!(order.treatment(), VoiceTreatment::Dub);
        let voice = PieceVoice {
            id: PieceVoiceId::new(),
            piece: piece.id,
            project: piece.project,
            order,
            file: "v.flac".into(),
            model: "m".into(),
            covered: vec![piece.stretch],
            said: Vec::new(),
            made_at: SystemTime::UNIX_EPOCH,
        };
        assert!(voice.missing(&piece, &[range(19_000, 44_000)]).is_empty());
        assert_eq!(
            voice.missing(&piece, &[range(20_000, 50_000)]),
            [range(40_000, 50_000)]
        );
        let masked = ["DAMN".to_owned(), "heck".to_owned()];
        let words = [word("Damn,", 0, 300)];
        assert_eq!(masks_said(&words, &masked), ["DAMN"]);
    }
}
