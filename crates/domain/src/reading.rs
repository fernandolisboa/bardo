//! Reading a long video (#706, `docs/spec/highlights.md`, *Reading a
//! source*): what is said in it, by whom and when, what else is heard, and
//! where the shot changes.
//!
//! A reading belongs to a file, by its fingerprint, and not to the source
//! video that asked for it: the same file added again finds what was read.
//! It is made of parts, each kept as soon as it is heard, so what is
//! missing of a range is always the range less the parts.

use std::collections::HashMap;
use std::ops::Range;
use std::time::Duration;

use crate::narration::key;
use crate::sentence_end::ends_sentence;
use crate::source_video::one_line;
use crate::{
    HeardSound, HeardWord, ProfileId, Provider, RepositoryError, SourceRange, Transcript,
    TranscriptionExtras,
};

/// A stretch not read that is shorter than this counts as read: too short
/// to hold a word, and to send.
const SLACK: Duration = Duration::from_secs(1);
/// Silence this long starts a new passage.
const PASSAGE_PAUSE: Duration = Duration::from_secs(2);
/// A passage this long ends at the next end of a sentence, and one this
/// much longer ends anyway.
const PASSAGE_WORDS: usize = 60;
const PASSAGE_WORDS_MOST: usize = 90;
/// The most characters a speaker's name holds.
pub const MAX_SPEAKER_NAME: usize = 80;

/// A word of a reading, timed from the start of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadWord {
    pub text: String,
    pub start: Duration,
    pub end: Duration,
    /// Who says it: a speaker's number in the reading.
    pub speaker: Option<u32>,
}

/// A stretch heard in one request, with what it answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadingPart {
    pub range: SourceRange,
    pub provider: Provider,
    pub model: String,
    /// What the provider could tell beside the words.
    pub told: TranscriptionExtras,
    pub words: Vec<ReadWord>,
    pub sounds: Vec<HeardSound>,
}

impl ReadingPart {
    /// `transcript`, heard in `range`'s sound, timed from the start of the
    /// file. Each part labels its speakers on its own, so its labels
    /// become new numbers from `next_speaker` on, in the order they first
    /// speak: that two parts' speakers are one person is for the user to
    /// say.
    pub fn heard(
        range: SourceRange,
        provider: Provider,
        told: TranscriptionExtras,
        transcript: Transcript,
        next_speaker: u32,
    ) -> Self {
        let at = |time: Duration| (range.start + time).min(range.end);
        let mut numbers: HashMap<String, u32> = HashMap::new();
        let mut speakers = transcript.speakers.into_iter();
        let mut words: Vec<ReadWord> = transcript
            .words
            .into_iter()
            .map(|HeardWord { text, start, end }| ReadWord {
                text,
                start: at(start),
                end: at(end),
                speaker: speakers.next().flatten().map(|label| {
                    let next = next_speaker + u32::try_from(numbers.len()).unwrap_or(0);
                    *numbers.entry(label).or_insert(next)
                }),
            })
            .collect();
        words.sort_by_key(|word| word.start);
        let mut sounds: Vec<HeardSound> = transcript
            .sounds
            .into_iter()
            .map(|HeardSound { text, start, end }| HeardSound {
                text,
                start: at(start),
                end: at(end),
            })
            .collect();
        sounds.sort_by_key(|sound| sound.start);
        Self {
            range,
            provider,
            model: transcript.model,
            told,
            words,
            sounds,
        }
    }

    /// The numbers of its speakers, each once, in order.
    pub fn speakers(&self) -> Vec<u32> {
        let mut numbers: Vec<u32> = self.words.iter().filter_map(|word| word.speaker).collect();
        numbers.sort_unstable();
        numbers.dedup();
        numbers
    }
}

/// A stretch whose shot changes were looked for, and where they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadingShots {
    pub range: SourceRange,
    pub changes: Vec<Duration>,
}

/// Someone who speaks, as one part's provider told them apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Speaker {
    pub number: u32,
    /// The name the user gave.
    pub name: Option<String>,
    /// The speaker the user said this one is.
    pub same_as: Option<u32>,
}

/// How much of a range is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReadingState {
    NotRead,
    Partly,
    Read,
}

/// The stretches of a file already read: what tells how much of a range
/// is missing, without its words.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReadStretches {
    pub words: Vec<SourceRange>,
    pub shots: Vec<SourceRange>,
}

impl ReadStretches {
    /// What is read of a file with no sound: there is nothing in it left
    /// to hear.
    pub fn of_silence(mut self) -> Self {
        self.words = vec![SourceRange {
            start: Duration::ZERO,
            end: Duration::MAX,
        }];
        self
    }

    /// What of `range` is still to be heard.
    pub fn missing_words(&self, range: SourceRange) -> Vec<SourceRange> {
        uncovered(range, &self.words)
    }

    /// Where in `range` shot changes are still to be looked for.
    pub fn missing_shots(&self, range: SourceRange) -> Vec<SourceRange> {
        uncovered(range, &self.shots)
    }

    pub fn state(&self, range: SourceRange) -> ReadingState {
        let words = self.missing_words(range);
        if words.is_empty() && self.missing_shots(range).is_empty() {
            ReadingState::Read
        } else if words == [range] {
            ReadingState::NotRead
        } else {
            ReadingState::Partly
        }
    }
}

/// `range` less the stretches in `covered`, in order.
fn uncovered(range: SourceRange, covered: &[SourceRange]) -> Vec<SourceRange> {
    let mut covered: Vec<SourceRange> = covered.to_vec();
    covered.sort_by_key(|stretch| stretch.start);
    let mut missing = Vec::new();
    let mut at = range.start;
    for stretch in covered {
        if stretch.start >= range.end {
            break;
        }
        if stretch.start >= at.saturating_add(SLACK) {
            missing.push(SourceRange {
                start: at,
                end: stretch.start,
            });
        }
        at = at.max(stretch.end);
    }
    if range.end >= at.saturating_add(SLACK) {
        missing.push(SourceRange {
            start: at,
            end: range.end,
        });
    }
    missing
}

/// What Bardo knows of a file's sound and shots.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Reading {
    /// In order, none overlapping another.
    pub parts: Vec<ReadingPart>,
    pub shots: Vec<ReadingShots>,
    /// By number.
    pub speakers: Vec<Speaker>,
}

impl Reading {
    pub fn stretches(&self) -> ReadStretches {
        ReadStretches {
            words: self.parts.iter().map(|part| part.range).collect(),
            shots: self.shots.iter().map(|shots| shots.range).collect(),
        }
    }

    /// The number the next speaker told apart gets.
    pub fn next_speaker(&self) -> u32 {
        self.speakers
            .iter()
            .map(|speaker| speaker.number)
            .chain(self.parts.iter().flat_map(ReadingPart::speakers))
            .max()
            .map_or(1, |last| last.saturating_add(1))
    }

    fn speaker(&self, number: u32) -> Option<&Speaker> {
        self.speakers
            .iter()
            .find(|speaker| speaker.number == number)
    }

    /// Who `number` is, once the user's joins are followed.
    pub fn person(&self, number: u32) -> u32 {
        let joined = |at: u32| {
            self.speaker(at)
                .and_then(|speaker| speaker.same_as)
                .filter(|next| *next != at)
        };
        let mut at = number;
        for _ in 0..self.speakers.len() {
            match joined(at) {
                Some(next) => at = next,
                None => return at,
            }
        }
        // Only rows a package brought could go in a circle: its lowest
        // number stands for all of it.
        let mut lowest = at;
        for _ in 0..self.speakers.len() {
            at = joined(at).unwrap_or(at);
            lowest = lowest.min(at);
        }
        lowest
    }

    /// The name the user gave the person `number` is.
    pub fn name(&self, number: u32) -> Option<&str> {
        self.speaker(self.person(number))
            .and_then(|speaker| speaker.name.as_deref())
    }

    fn entry(&mut self, number: u32) -> &mut Speaker {
        let index = match self
            .speakers
            .iter()
            .position(|speaker| speaker.number == number)
        {
            Some(index) => index,
            None => {
                self.speakers.push(Speaker {
                    number,
                    name: None,
                    same_as: None,
                });
                self.speakers.len() - 1
            }
        };
        &mut self.speakers[index]
    }

    /// Names the person `number` is; an empty name takes it away. The
    /// speaker to keep.
    pub fn name_speaker(&mut self, number: u32, name: &str) -> Speaker {
        let person = self.person(number);
        let speaker = self.entry(person);
        speaker.name = one_line(name, MAX_SPEAKER_NAME);
        speaker.clone()
    }

    /// Says that the person `number` is and the one `other` is are the
    /// same: `other`'s stays, with its name, or with `number`'s when it
    /// has none. The speakers to keep; none when they already are one.
    pub fn join_speakers(&mut self, number: u32, other: u32) -> Vec<Speaker> {
        let (from, into) = (self.person(number), self.person(other));
        if from == into {
            return Vec::new();
        }
        let name = self.entry(from).name.take();
        let from = {
            let from = self.entry(from);
            from.same_as = Some(into);
            from.clone()
        };
        let into = self.entry(into);
        if into.name.is_none() {
            into.name = name;
        }
        vec![from, into.clone()]
    }

    /// Takes back that `number` is someone else. The speaker to keep.
    pub fn separate_speaker(&mut self, number: u32) -> Speaker {
        let speaker = self.entry(number);
        speaker.same_as = None;
        speaker.clone()
    }

    /// What is read of `range`, ready to show and search.
    pub fn text(&self, range: SourceRange) -> ReadText {
        let within = |at: Duration| at >= range.start && at < range.end;
        let mut parts: Vec<&ReadingPart> = self.parts.iter().collect();
        parts.sort_by_key(|part| part.range.start);
        let mut words = Vec::new();
        let mut sounds = Vec::new();
        for part in &parts {
            words.extend(
                part.words
                    .iter()
                    .filter(|word| within(word.start))
                    .map(|word| ReadWord {
                        speaker: word.speaker.map(|number| self.person(number)),
                        ..word.clone()
                    }),
            );
            sounds.extend(
                part.sounds
                    .iter()
                    .filter(|sound| within(sound.start))
                    .cloned(),
            );
        }
        let mut shots: Vec<Duration> = self
            .shots
            .iter()
            .flat_map(|shots| shots.changes.iter().copied())
            .filter(|at| within(*at))
            .collect();
        shots.sort_unstable();
        shots.dedup();
        let passages = passages(&words, &sounds, &shots);
        ReadText {
            words,
            sounds,
            shots,
            passages,
        }
    }

    /// The people heard in `range`, in the order they first speak.
    pub fn people(&self, range: SourceRange) -> Vec<Person> {
        let mut people: Vec<Person> = Vec::new();
        for word in self
            .parts
            .iter()
            .flat_map(|part| &part.words)
            .filter(|word| word.start >= range.start && word.start < range.end)
        {
            let Some(number) = word.speaker else {
                continue;
            };
            let person = self.person(number);
            let index = match people.iter().position(|held| held.number == person) {
                Some(index) => index,
                None => {
                    people.push(Person {
                        number: person,
                        name: self.name(person).map(str::to_owned),
                        joined: self
                            .speakers
                            .iter()
                            .filter(|speaker| speaker.same_as == Some(person))
                            .map(|speaker| speaker.number)
                            .collect(),
                        first: word.start,
                        talk: Duration::ZERO,
                    });
                    people.len() - 1
                }
            };
            people[index].first = people[index].first.min(word.start);
            people[index].talk += word.end.saturating_sub(word.start);
        }
        people.sort_by_key(|person| person.first);
        people
    }
}

/// Someone heard in a range, with the speakers the user said are the same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub number: u32,
    pub name: Option<String>,
    /// The speakers joined to this one, which can be separated again.
    pub joined: Vec<u32>,
    pub first: Duration,
    /// How long this person is heard speaking.
    pub talk: Duration,
}

/// Something of a passage, in the order it is heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece {
    /// An index into [`ReadText::words`].
    Word(usize),
    /// An index into [`ReadText::sounds`].
    Sound(usize),
    /// The picture changes to another shot. Changes with nothing heard
    /// between them are one.
    Shot(Duration),
}

/// What one person says in one go, with what is heard and seen meanwhile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage {
    pub start: Duration,
    pub end: Duration,
    pub speaker: Option<u32>,
    pub pieces: Vec<Piece>,
}

/// A range's words, sounds and shots, in passages.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReadText {
    pub words: Vec<ReadWord>,
    pub sounds: Vec<HeardSound>,
    pub shots: Vec<Duration>,
    pub passages: Vec<Passage>,
}

impl ReadText {
    /// The word heard at `at`: the last that started.
    pub fn word_at(&self, at: Duration) -> Option<usize> {
        self.words
            .partition_point(|word| word.start <= at)
            .checked_sub(1)
    }

    /// The passage that holds the word `index`.
    pub fn passage_of(&self, index: usize) -> Option<usize> {
        self.passages
            .iter()
            .position(|passage| passage.pieces.contains(&Piece::Word(index)))
    }

    /// Where `asked` is said, as ranges of words. Case, accents and
    /// punctuation do not count, and it may start or end inside a word.
    pub fn find(&self, asked: &str) -> Vec<Range<usize>> {
        let asked: Vec<String> = asked
            .split_whitespace()
            .map(key)
            .filter(|word| !word.is_empty())
            .collect();
        let Some((last, before)) = asked.split_last() else {
            return Vec::new();
        };
        // A piece that is only punctuation holds no word.
        let said: Vec<(usize, String)> = self
            .words
            .iter()
            .enumerate()
            .flat_map(|(index, word)| {
                word.text
                    .split_whitespace()
                    .map(move |piece| (index, key(piece)))
            })
            .filter(|(_, word)| !word.is_empty())
            .collect();
        let mut found = Vec::new();
        let mut at = 0;
        while at + asked.len() <= said.len() {
            let window = &said[at..at + asked.len()];
            let matches = match before.split_first() {
                None => window[0].1.contains(last.as_str()),
                Some((first, middle)) => {
                    window[0].1.ends_with(first.as_str())
                        && window[1..]
                            .iter()
                            .zip(middle)
                            .all(|(said, asked)| said.1 == *asked)
                        && window[asked.len() - 1].1.starts_with(last.as_str())
                }
            };
            if matches {
                found.push(window[0].0..window[asked.len() - 1].0 + 1);
                at += asked.len();
            } else {
                at += 1;
            }
        }
        found.dedup();
        found
    }
}

/// Whether `word` has the mark of an end, whatever it is.
pub(crate) fn is_marked(word: &str) -> bool {
    word.trim_end_matches(['"', '\'', '”', '’', ')', '»'])
        .ends_with(['.', '!', '?', '…', '。', '！', '？'])
}

/// Whether the word at `index` ends a sentence.
pub(crate) fn sentence_ends_at(words: &[ReadWord], index: usize) -> bool {
    let word = |index: usize| words.get(index).map(|word| word.text.trim());
    let Some(said) = word(index) else {
        return false;
    };
    ends_sentence(index.checked_sub(1).and_then(word), said, word(index + 1))
        || said
            .trim_end_matches(['"', '\'', '”', '’', ')', '»'])
            .ends_with(['。', '！', '？'])
}

fn passages(words: &[ReadWord], sounds: &[HeardSound], shots: &[Duration]) -> Vec<Passage> {
    // Everything heard, in order: a sound starting with a word comes first.
    let mut heard: Vec<(Duration, Duration, Piece)> = sounds
        .iter()
        .enumerate()
        .map(|(index, sound)| (sound.start, sound.end, Piece::Sound(index)))
        .chain(
            words
                .iter()
                .enumerate()
                .map(|(index, word)| (word.start, word.end, Piece::Word(index))),
        )
        .collect();
    heard.sort_by_key(|(start, _, _)| *start);

    let mut passages: Vec<Passage> = Vec::new();
    let mut shots = shots.iter().copied().peekable();
    // Of the open passage: its words so far, and whether the last ended a
    // sentence.
    let (mut count, mut closed) = (0, false);
    for (start, end, piece) in heard {
        let mut shot = None;
        while let Some(at) = shots.next_if(|at| *at <= start) {
            shot = Some(Piece::Shot(at));
        }
        let speaker = match piece {
            Piece::Word(index) => words[index].speaker,
            _ => None,
        };
        let goes_on = passages.last().is_some_and(|open| {
            let same = match piece {
                // A word nobody was told apart for stays with who speaks,
                // and a passage that began with a sound takes who comes.
                Piece::Word(_) => speaker.is_none() || open.speaker == speaker || count == 0,
                _ => true,
            };
            let full = count >= PASSAGE_WORDS_MOST || (count >= PASSAGE_WORDS && closed);
            same && start < open.end + PASSAGE_PAUSE && !(full && matches!(piece, Piece::Word(_)))
        });
        if !goes_on {
            passages.push(Passage {
                start,
                end,
                speaker,
                pieces: Vec::new(),
            });
            (count, closed) = (0, false);
        }
        let Some(open) = passages.last_mut() else {
            continue;
        };
        open.pieces.extend(shot);
        open.pieces.push(piece);
        open.end = open.end.max(end);
        if let Piece::Word(index) = piece {
            open.speaker = open.speaker.or(speaker);
            count += 1;
            closed = sentence_ends_at(words, index);
        }
    }
    passages
}

/// Keeps what is read of the user's files, by fingerprint.
pub trait ReadingRepository: Send + Sync {
    /// All that is read of a file.
    fn reading(
        &self,
        owner: ProfileId,
        fingerprint: &str,
    ) -> Result<Option<Reading>, RepositoryError>;

    /// Which stretches of each file are read, without their words.
    fn read_stretches(
        &self,
        owner: ProfileId,
    ) -> Result<HashMap<String, ReadStretches>, RepositoryError>;

    /// Keeps a part just heard, and its speakers. `false`, and nothing
    /// kept, once nothing of `owner` uses the file any more.
    fn save_reading_part(
        &self,
        owner: ProfileId,
        fingerprint: &str,
        part: &ReadingPart,
    ) -> Result<bool, RepositoryError>;

    /// Keeps where the shot changes in a stretch; `false` as above.
    fn save_reading_shots(
        &self,
        owner: ProfileId,
        fingerprint: &str,
        shots: &ReadingShots,
    ) -> Result<bool, RepositoryError>;

    /// Keeps the speakers' names and joins; a reading that is gone keeps
    /// nothing.
    fn save_speakers(
        &self,
        owner: ProfileId,
        fingerprint: &str,
        speakers: &[Speaker],
    ) -> Result<(), RepositoryError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    fn range(start: u64, end: u64) -> SourceRange {
        SourceRange {
            start: Duration::from_secs(start),
            end: Duration::from_secs(end),
        }
    }

    const BOTH: TranscriptionExtras = TranscriptionExtras {
        speakers: true,
        sounds: true,
    };

    /// Words half a second apart, each `speaker:text`, from `from` seconds
    /// of the file on; `-` waits three seconds.
    fn part(from: u64, to: u64, next: u32, said: &str) -> ReadingPart {
        let mut transcript = Transcript {
            model: "listener".into(),
            ..Transcript::default()
        };
        let mut at = ms(0);
        for token in said.split_whitespace() {
            if token == "-" {
                at += ms(3000);
                continue;
            }
            let (speaker, text) = token.split_once(':').unwrap_or(("", token));
            if speaker == "sound" {
                transcript.sounds.push(HeardSound {
                    text: text.into(),
                    start: at,
                    end: at + ms(400),
                });
            } else {
                transcript.words.push(HeardWord {
                    text: text.into(),
                    start: at,
                    end: at + ms(400),
                });
                transcript
                    .speakers
                    .push((!speaker.is_empty()).then(|| speaker.to_owned()));
            }
            at += ms(500);
        }
        ReadingPart::heard(
            range(from, to),
            Provider::ElevenLabs,
            BOTH,
            transcript,
            next,
        )
    }

    fn reading(parts: Vec<ReadingPart>) -> Reading {
        let mut reading = Reading::default();
        for part in parts {
            for number in part.speakers() {
                reading.entry(number);
            }
            reading.parts.push(part);
        }
        reading
    }

    /// Each passage as `speaker: words`, sounds in brackets, shots as `|`.
    fn shown(text: &ReadText) -> Vec<String> {
        text.passages
            .iter()
            .map(|passage| {
                let said: Vec<String> = passage
                    .pieces
                    .iter()
                    .map(|piece| match piece {
                        Piece::Word(index) => text.words[*index].text.clone(),
                        Piece::Sound(index) => format!("({})", text.sounds[*index].text),
                        Piece::Shot(_) => "|".into(),
                    })
                    .collect();
                let who = passage.speaker.map_or("-".into(), |n| n.to_string());
                format!("{who}: {}", said.join(" "))
            })
            .collect()
    }

    #[test]
    fn what_is_missing_is_the_range_less_what_was_read() {
        let read = |words: &[(u64, u64)]| ReadStretches {
            words: words.iter().map(|(a, b)| range(*a, *b)).collect(),
            shots: vec![range(0, 10_000)],
        };
        let whole = range(100, 1000);
        assert_eq!(read(&[]).missing_words(whole), [whole]);
        assert_eq!(read(&[(0, 2000)]).missing_words(whole), []);
        // Longer at both ends, with a hole; in any order.
        assert_eq!(
            read(&[(600, 700), (200, 300)]).missing_words(whole),
            [range(100, 200), range(300, 600), range(700, 1000)]
        );
        // Outside the range, and touching it.
        assert_eq!(
            read(&[(0, 100), (1000, 1200)]).missing_words(whole),
            [whole]
        );
        assert_eq!(read(&[]).state(whole), ReadingState::NotRead);
        assert_eq!(read(&[(0, 500)]).state(whole), ReadingState::Partly);
        assert_eq!(read(&[(0, 1000)]).state(whole), ReadingState::Read);
        // Heard whole, with the shots still to look for.
        let heard = ReadStretches {
            words: vec![whole],
            shots: Vec::new(),
        };
        assert_eq!(heard.state(whole), ReadingState::Partly);
        assert_eq!(heard.missing_shots(whole), [whole]);
    }

    #[test]
    fn a_sliver_counts_as_read() {
        let read = ReadStretches {
            words: vec![SourceRange {
                start: ms(400),
                end: ms(59_300),
            }],
            shots: vec![range(0, 60)],
        };
        assert_eq!(read.missing_words(range(0, 60)), []);
        assert_eq!(read.state(range(0, 60)), ReadingState::Read);
    }

    #[test]
    fn a_part_is_timed_from_the_start_of_the_file_and_numbers_its_speakers() {
        let part = part(600, 602, 4, "b:One a:two b:three four five");
        let words: Vec<(Duration, Duration, Option<u32>)> = part
            .words
            .iter()
            .map(|word| (word.start, word.end, word.speaker))
            .collect();
        assert_eq!(
            words,
            [
                (ms(600_000), ms(600_400), Some(4)),
                (ms(600_500), ms(600_900), Some(5)),
                (ms(601_000), ms(601_400), Some(4)),
                (ms(601_500), ms(601_900), None),
                // Never past the part's end.
                (ms(602_000), ms(602_000), None),
            ]
        );
        assert_eq!(part.speakers(), [4, 5]);
        assert_eq!(reading(vec![part]).next_speaker(), 6);
        assert_eq!(Reading::default().next_speaker(), 1);
    }

    #[test]
    fn passages_follow_who_speaks_and_the_pauses() {
        let mut reading = reading(vec![part(
            0,
            100,
            1,
            "a:Why a:coffee? sound:laughter b:Because b:yes. uh - b:Well. - sound:applause",
        )]);
        reading.shots.push(ReadingShots {
            range: range(0, 100),
            // Two with nothing between, one inside, one after the end.
            changes: vec![ms(100), ms(550), ms(700), ms(1450), ms(90_000)],
        });
        assert_eq!(
            shown(&reading.text(range(0, 100))),
            [
                "1: Why | coffee? | (laughter)",
                "2: | Because yes. uh",
                "2: Well.",
                "-: (applause)",
            ]
        );
    }

    #[test]
    fn a_long_passage_breaks_at_the_end_of_a_sentence() {
        let said = "word ".repeat(70) + "end. " + &"word ".repeat(100);
        let text = reading(vec![part(0, 1000, 1, &said)]).text(range(0, 1000));
        let lengths: Vec<usize> = text.passages.iter().map(|p| p.pieces.len()).collect();
        assert_eq!(lengths, [71, 90, 10]);
    }

    #[test]
    fn only_the_range_is_shown() {
        let reading = reading(vec![
            part(100, 200, 2, "a:later"),
            part(0, 50, 1, "a:first a:second"),
        ]);
        assert_eq!(
            shown(&reading.text(range(0, 200))),
            ["1: first second", "2: later"]
        );
        assert_eq!(shown(&reading.text(range(50, 200))), ["2: later"]);
        assert_eq!(
            reading
                .people(range(0, 200))
                .iter()
                .map(|person| person.number)
                .collect::<Vec<_>>(),
            [1, 2]
        );
    }

    #[test]
    fn the_word_heard_now_is_the_last_that_started() {
        let text = reading(vec![part(0, 60, 1, "one two - three")]).text(range(0, 60));
        assert_eq!(text.word_at(ms(0)), Some(0));
        assert_eq!(text.word_at(ms(499)), Some(0));
        assert_eq!(text.word_at(ms(500)), Some(1));
        assert_eq!(text.word_at(ms(50_000)), Some(2));
        assert_eq!(text.passage_of(2), Some(1));
        assert_eq!(ReadText::default().word_at(ms(5)), None);
    }

    #[test]
    fn search_forgives_case_accents_and_punctuation() {
        let text = reading(vec![part(
            0,
            60,
            1,
            "Olá, — você não sabe: a Ação começa. Você, não.",
        )])
        .text(range(0, 60));
        assert_eq!(text.find("acao"), std::slice::from_ref(&(6..7)));
        assert_eq!(text.find("VOCÊ NÃO"), [2..4, 8..10]);
        // As it is typed: the last word may be half written.
        assert_eq!(text.find("a aç"), std::slice::from_ref(&(5..7)));
        assert_eq!(text.find("omeç"), std::slice::from_ref(&(7..8)));
        // Punctuation alone between two words does not part them.
        assert_eq!(text.find("ola voce"), std::slice::from_ref(&(0..3)));
        assert_eq!(text.find("nada"), []);
        assert_eq!(text.find("  … "), []);
    }

    #[test]
    fn speakers_are_named_joined_and_separated() {
        let mut reading = reading(vec![
            part(0, 50, 1, "a:Hi b:Hello"),
            part(50, 100, 3, "a:So b:Yes"),
        ]);
        assert_eq!(
            reading.name_speaker(1, "  Ana\nMaria "),
            Speaker {
                number: 1,
                name: Some("Ana Maria".into()),
                same_as: None
            }
        );
        // 4 is Ana: her name stays.
        assert_eq!(reading.join_speakers(4, 1).len(), 2);
        assert_eq!(reading.name(4), Some("Ana Maria"));
        assert_eq!(
            shown(&reading.text(range(0, 100))),
            ["1: Hi", "2: Hello", "3: So", "1: Yes"]
        );
        let people = reading.people(range(0, 100));
        assert_eq!(people[0].joined, [4]);
        assert_eq!(people[0].talk, ms(800));
        // Naming a joined one names the person.
        assert_eq!(reading.name_speaker(4, "Ana").number, 1);
        // Ana joined to someone without a name takes hers along, and those
        // joined to her follow.
        reading.join_speakers(1, 2);
        assert_eq!(reading.name(2), Some("Ana"));
        assert_eq!(reading.person(4), 2);
        assert_eq!(reading.join_speakers(4, 2), []);
        // Taken back.
        reading.separate_speaker(1);
        assert_eq!(reading.person(4), 1);
        assert_eq!(reading.name(1), None);
        assert_eq!(reading.name_speaker(2, " ").name, None);
    }

    #[test]
    fn joins_in_a_circle_end() {
        let mut reading = reading(vec![part(0, 50, 1, "a:Hi b:Hello")]);
        for (number, same_as) in [(1, 2), (2, 1)] {
            reading.entry(number).same_as = Some(same_as);
        }
        let _ = reading.person(1);
        assert_eq!(reading.people(range(0, 50)).len(), 1);
    }

    #[test]
    fn a_file_with_no_sound_has_no_words_to_read() {
        let silent = ReadStretches::default().of_silence();
        let whole = range(0, 3_600);
        assert_eq!(silent.missing_words(whole), []);
        // Its shots are still to be found.
        assert_eq!(silent.state(whole), ReadingState::Partly);
        assert_eq!(silent.missing_shots(whole), [whole]);
    }
}
