//! Speech synthesis (PRD stories 31-32): a voice provider (ElevenLabs)
//! reads text aloud with a persona's voice and says when each character is
//! spoken, so generated narration needs no speech-to-text. The interface
//! hides the provider's protocol; callers say what to read and with which
//! voice, and get MP3 audio back with its character timings.
//!
//! Speech alignment (PRD story 33) gives the same character timings for a
//! recording the user made of the text, so imported narration is timed
//! like generated narration.
//!
//! A capture's speech (#189) is transcribed to check it follows the
//! script, then converted into the persona's voice or cleaned of every
//! other sound.

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use crate::narration::{key, spoken_words};
use crate::{
    ApiKey, BilledUse, GenerationPresets, HeardWord, MIN_SCRIPT_COVERAGE, Metered, NarrationModel,
    Provider, ProviderFailure, VoiceRef, script_coverage,
};

/// When one character of the spoken text is heard. Providers time
/// characters of the text they read, whitespace and punctuation included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharTiming {
    /// Usually one character; providers may group a few.
    pub text: String,
    pub start: Duration,
    pub end: Duration,
}

/// The character timings of a piece of speech, in reading order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Alignment {
    pub chars: Vec<CharTiming>,
}

impl Alignment {
    /// When the last character ends; zero when nothing is timed.
    pub fn end(&self) -> Duration {
        self.chars.iter().map(|c| c.end).max().unwrap_or_default()
    }

    /// Appends `next`, heard `offset` after this alignment's audio began,
    /// with a space between so words of the two never run together.
    pub fn append(&mut self, next: &Alignment, offset: Duration) {
        if !self.chars.is_empty() && !next.chars.is_empty() {
            self.chars.push(CharTiming {
                text: " ".into(),
                start: offset,
                end: offset,
            });
        }
        self.chars.extend(next.chars.iter().map(|c| CharTiming {
            text: c.text.clone(),
            start: c.start + offset,
            end: c.end + offset,
        }));
    }
}

/// What to read, and how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeechRequest {
    pub voice: VoiceRef,
    /// The model an ElevenLabs voice is read with (#732); a Google voice
    /// has one model and ignores it.
    pub model: NarrationModel,
    pub presets: GenerationPresets,
    pub text: String,
    /// Text read just before and after this one, when a long text is read
    /// in parts, so the voice keeps its intonation across the joins. Not
    /// read aloud.
    pub previous_text: Option<String>,
    pub next_text: Option<String>,
}

/// The spoken text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Speech {
    /// MP3 audio.
    pub audio: Vec<u8>,
    pub alignment: Alignment,
    /// The model that spoke, as the provider names it.
    pub model: String,
    /// What each call that made it billed, in the order they were made,
    /// each under its own model (#575): one for ElevenLabs (characters,
    /// i.e. credits), two for a Google voice (the voice's text and audio
    /// tokens, then the transcriber's audio). Cost tracking builds on it.
    pub billed: Vec<BilledUse>,
}

/// Speech a voice read without saying when each character is heard: what
/// a provider without timings returns (#575).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadSpeech {
    /// WAV audio.
    pub audio: Vec<u8>,
    /// The model that spoke, as the provider names it.
    pub model: String,
    /// What the call used: text tokens in, audio tokens out.
    pub usage: Metered,
}

/// Reads text aloud with a voice, without timings (Gemini's speech
/// models). The app composes it with the media crate and a transcriber
/// into a `SpeechSynthesizer`. Calls the network and blocks, so it runs
/// inside a job.
pub trait VoiceReader: Send + Sync {
    /// The provider whose voices it reads with and whose key it needs.
    fn provider(&self) -> Provider;

    /// The longest text one request reads, in characters.
    fn max_chars(&self) -> usize;

    fn read(&self, key: &ApiKey, request: &SpeechRequest) -> Result<ReadSpeech, ProviderFailure>;
}

impl<T: VoiceReader + ?Sized> VoiceReader for Arc<T> {
    fn provider(&self) -> Provider {
        (**self).provider()
    }

    fn max_chars(&self) -> usize {
        (**self).max_chars()
    }

    fn read(&self, key: &ApiKey, request: &SpeechRequest) -> Result<ReadSpeech, ProviderFailure> {
        (**self).read(key, request)
    }
}

/// Times each character of `text` from the words a transcriber heard in
/// a reading of it (#575): the heard words are matched to the text's
/// words in order (the longest run found in both, as `script_coverage`
/// counts it), a matched word takes its heard time, spread evenly over
/// its characters, and the spaces between words take the gaps between
/// them. A stretch of text words with no match (a number, an abbreviation
/// or a name heard otherwise than written) takes its time from the matched
/// words around it, shared by the stretch's letters.
///
/// Fails with the coverage, in thousandths, when it is below
/// [`MIN_SCRIPT_COVERAGE`]: then the reading does not follow the text
/// closely enough for its timings to be trusted.
pub fn align_heard(text: &str, heard: &[HeardWord]) -> Result<Alignment, u16> {
    let coverage = script_coverage(text, heard);
    if coverage < MIN_SCRIPT_COVERAGE {
        return Err(coverage);
    }
    let words = spoken_words(text);
    let keys: Vec<String> = words
        .iter()
        .map(|range| key(&text[range.clone()]))
        .collect();
    let tokens = heard_tokens(heard);
    let anchors = matches(&keys, &tokens);

    // Each text word's time: its match's, else shared from the gap around.
    let mut times: Vec<Option<(Duration, Duration)>> = vec![None; words.len()];
    for (word, token) in &anchors {
        times[*word] = Some((tokens[*token].1, tokens[*token].2));
    }
    let first_heard = tokens.first().map_or(Duration::ZERO, |token| token.1);
    let last_heard = tokens.iter().map(|token| token.2).max().unwrap_or_default();
    let mut index = 0;
    while index < words.len() {
        if times[index].is_some() {
            index += 1;
            continue;
        }
        let run_start = index;
        while index < words.len() && times[index].is_none() {
            index += 1;
        }
        let from = match run_start.checked_sub(1).and_then(|before| times[before]) {
            Some((_, end)) => end,
            None => first_heard.min(
                times
                    .get(index)
                    .copied()
                    .flatten()
                    .map_or(first_heard, |t| t.0),
            ),
        };
        let to = match times.get(index).copied().flatten() {
            Some((start, _)) => start,
            None => last_heard.max(from),
        }
        .max(from);
        let weights: Vec<u32> = (run_start..index)
            .map(|word| keys[word].chars().count().max(1) as u32)
            .collect();
        let total: u32 = weights.iter().sum();
        let span = to - from;
        let mut done = 0;
        for (offset, weight) in weights.iter().enumerate() {
            let start = from + span * done / total;
            done += weight;
            let end = from + span * done / total;
            times[run_start + offset] = Some((start, end));
        }
    }

    // Each character: its word's time spread over it, or the gap's.
    let mut chars = Vec::with_capacity(text.len());
    let mut at = 0;
    let mut previous_end = times
        .first()
        .copied()
        .flatten()
        .map_or(Duration::ZERO, |t| t.0);
    for (word, range) in words.iter().enumerate() {
        let (start, end) = times[word].unwrap_or((previous_end, previous_end));
        let start = start.max(previous_end);
        let end = end.max(start);
        spread(&mut chars, &text[at..range.start], previous_end, start);
        spread_word(&mut chars, &text[range.clone()], start, end);
        previous_end = end;
        at = range.end;
    }
    spread(&mut chars, &text[at..], previous_end, previous_end);
    Ok(Alignment { chars })
}

/// Heard words split at whitespace, each piece with its share of the
/// word's time, keyed as text words are; pieces with no letter or digit
/// are left out.
fn heard_tokens(heard: &[HeardWord]) -> Vec<(String, Duration, Duration)> {
    let mut tokens = Vec::new();
    for word in heard {
        let pieces: Vec<String> = word.text.split_whitespace().map(key).collect();
        let count = pieces.len().max(1) as u32;
        let span = word.end.saturating_sub(word.start);
        for (index, piece) in pieces.into_iter().enumerate() {
            if piece.is_empty() {
                continue;
            }
            let index = index as u32;
            tokens.push((
                piece,
                word.start + span * index / count,
                word.start + span * (index + 1) / count,
            ));
        }
    }
    tokens
}

/// The pairs (text word, heard token) of the longest run of words found
/// in both in the same order, first to last.
fn matches(keys: &[String], tokens: &[(String, Duration, Duration)]) -> Vec<(usize, usize)> {
    let (n, m) = (keys.len(), tokens.len());
    let width = m + 1;
    let mut table = vec![0u32; (n + 1) * width];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[i * width + j] = if !keys[i].is_empty() && keys[i] == tokens[j].0 {
                table[(i + 1) * width + j + 1] + 1
            } else {
                table[(i + 1) * width + j].max(table[i * width + j + 1])
            };
        }
    }
    let mut pairs = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if !keys[i].is_empty() && keys[i] == tokens[j].0 {
            pairs.push((i, j));
            i += 1;
            j += 1;
        } else if table[(i + 1) * width + j] >= table[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    pairs
}

/// Times a word's letters and digits evenly from `start` to `end`; the
/// punctuation attached to it takes no time, where it stands.
fn spread_word(chars: &mut Vec<CharTiming>, word: &str, start: Duration, end: Duration) {
    let count = word.chars().filter(|c| c.is_alphanumeric()).count() as u32;
    if count == 0 {
        return spread(chars, word, start, end);
    }
    let span = end.saturating_sub(start);
    let mut done = 0;
    for c in word.chars() {
        let at = start + span * done / count;
        let (from, to) = if c.is_alphanumeric() {
            done += 1;
            (at, start + span * done / count)
        } else {
            (at, at)
        };
        chars.push(CharTiming {
            text: c.to_string(),
            start: from,
            end: to,
        });
    }
}

/// Times the characters of `piece` evenly from `start` to `end`.
fn spread(chars: &mut Vec<CharTiming>, piece: &str, start: Duration, end: Duration) {
    let count = piece.chars().count() as u32;
    let span = end.saturating_sub(start);
    for (index, c) in piece.chars().enumerate() {
        let index = index as u32;
        chars.push(CharTiming {
            text: c.to_string(),
            start: start + span * index / count,
            end: start + span * (index + 1) / count,
        });
    }
}

/// Reads text aloud. Calls the network and blocks, so it runs inside a job.
pub trait SpeechSynthesizer: Send + Sync {
    /// The provider whose key it needs and whose prices it is billed at.
    fn provider(&self) -> Provider;

    /// The longest text one request reads, in characters. Longer texts are
    /// read in parts (`split_for_speech`).
    fn max_chars(&self) -> usize;

    fn synthesize(&self, key: &ApiKey, request: &SpeechRequest) -> Result<Speech, ProviderFailure>;
}

impl<T: SpeechSynthesizer + ?Sized> SpeechSynthesizer for Arc<T> {
    fn provider(&self) -> Provider {
        (**self).provider()
    }

    fn max_chars(&self) -> usize {
        (**self).max_chars()
    }

    fn synthesize(&self, key: &ApiKey, request: &SpeechRequest) -> Result<Speech, ProviderFailure> {
        (**self).synthesize(key, request)
    }
}

/// A recording to align with the text it reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlignmentRequest<'a> {
    /// The audio file's bytes, as the user recorded it.
    pub audio: &'a [u8],
    /// The file's name, which tells the provider its format.
    pub file_name: &'a str,
    /// What the recording says.
    pub text: &'a str,
}

/// When each character of a recording's text is heard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlignedSpeech {
    pub alignment: Alignment,
    /// The aligner, as the provider names it.
    pub model: String,
}

/// Times the words of a recording the user made (PRD story 33): forced
/// alignment, which needs the text the recording reads. Calls the network
/// and blocks, so it runs inside a job. Transcribing a recording without
/// its text (speech-to-text with timestamps) is a later adapter.
pub trait SpeechAligner: Send + Sync {
    /// The provider whose key it needs and whose prices it is billed at.
    fn provider(&self) -> Provider;

    fn align(
        &self,
        key: &ApiKey,
        request: &AlignmentRequest<'_>,
    ) -> Result<AlignedSpeech, ProviderFailure>;
}

impl<T: SpeechAligner + ?Sized> SpeechAligner for Arc<T> {
    fn provider(&self) -> Provider {
        (**self).provider()
    }

    fn align(
        &self,
        key: &ApiKey,
        request: &AlignmentRequest<'_>,
    ) -> Result<AlignedSpeech, ProviderFailure> {
        (**self).align(key, request)
    }
}

/// What a transcription is asked for beside the words (#706). A capture's
/// speech and a heard narration ask for neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TranscriptionExtras {
    /// Who says each word.
    pub speakers: bool,
    /// What is heard beside speech: laughter, applause, music.
    pub sounds: bool,
}

/// What a transcriber can tell beside the words, and how long a recording
/// it takes at once when asked for all of it (#706).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TranscriptionOffer {
    pub extras: TranscriptionExtras,
    pub longest: Duration,
}

/// A recording to transcribe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TranscriptionRequest<'a> {
    /// The audio file's bytes.
    pub audio: &'a [u8],
    /// The file's name, which tells the provider its format.
    pub file_name: &'a str,
    /// The language spoken (ISO 639-1), when known.
    pub language: Option<&'a str>,
    /// What to tell beside the words. One the transcriber does not offer
    /// is left out of the answer, not refused.
    pub extras: TranscriptionExtras,
}

/// A sound heard beside speech, in the provider's words ("laughter").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeardSound {
    pub text: String,
    pub start: Duration,
    pub end: Duration,
}

/// What a recording says, word by word.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Transcript {
    pub words: Vec<HeardWord>,
    /// Who says each word, as the provider labels them in this recording:
    /// one for each of `words`, or none at all when it was not asked or
    /// told.
    pub speakers: Vec<Option<String>>,
    /// What is heard beside speech; empty when not asked or told.
    pub sounds: Vec<HeardSound>,
    /// The model that listened, as the provider names it.
    pub model: String,
}

/// Writes down what a recording says, with when each word is heard
/// (speech-to-text). A capture's speech is checked against its script with
/// it before anything else is paid for. Calls the network and blocks, so
/// it runs inside a job.
pub trait SpeechTranscriber: Send + Sync {
    /// The provider whose key it needs and whose prices it is billed at.
    fn provider(&self) -> Provider;

    /// What it can tell beside the words.
    fn offer(&self) -> TranscriptionOffer;

    fn transcribe(
        &self,
        key: &ApiKey,
        request: &TranscriptionRequest<'_>,
    ) -> Result<Transcript, ProviderFailure>;
}

impl<T: SpeechTranscriber + ?Sized> SpeechTranscriber for Arc<T> {
    fn provider(&self) -> Provider {
        (**self).provider()
    }

    fn offer(&self) -> TranscriptionOffer {
        (**self).offer()
    }

    fn transcribe(
        &self,
        key: &ApiKey,
        request: &TranscriptionRequest<'_>,
    ) -> Result<Transcript, ProviderFailure> {
        (**self).transcribe(key, request)
    }
}

/// Speech to convert into another voice, or to clean.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceChangeRequest<'a> {
    /// The audio file's bytes.
    pub audio: &'a [u8],
    /// The file's name, which tells the provider its format.
    pub file_name: &'a str,
}

/// Speech the provider made from a recording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedSpeech {
    /// The audio file's bytes: MP3 or WAV.
    pub audio: Vec<u8>,
    /// The model that made it, as the provider names it.
    pub model: String,
}

/// Converts recorded speech into a persona's voice, keeping its timing
/// and delivery, so lips filmed with it stay in sync (speech-to-speech).
/// The provider takes a limited length at once; longer speech goes in
/// parts. Calls the network and blocks, so it runs inside a job.
pub trait VoiceChanger: Send + Sync {
    /// The longest speech one request takes.
    fn max_length(&self) -> Duration;

    fn change(
        &self,
        key: &ApiKey,
        voice: &VoiceRef,
        presets: GenerationPresets,
        request: &VoiceChangeRequest<'_>,
    ) -> Result<ChangedSpeech, ProviderFailure>;
}

impl<T: VoiceChanger + ?Sized> VoiceChanger for Arc<T> {
    fn max_length(&self) -> Duration {
        (**self).max_length()
    }

    fn change(
        &self,
        key: &ApiKey,
        voice: &VoiceRef,
        presets: GenerationPresets,
        request: &VoiceChangeRequest<'_>,
    ) -> Result<ChangedSpeech, ProviderFailure> {
        (**self).change(key, voice, presets, request)
    }
}

/// Keeps only the voice of a recording: music, noise and room sound go.
/// Calls the network and blocks, so it runs inside a job.
pub trait VoiceIsolator: Send + Sync {
    fn isolate(
        &self,
        key: &ApiKey,
        request: &VoiceChangeRequest<'_>,
    ) -> Result<ChangedSpeech, ProviderFailure>;
}

impl<T: VoiceIsolator + ?Sized> VoiceIsolator for Arc<T> {
    fn isolate(
        &self,
        key: &ApiKey,
        request: &VoiceChangeRequest<'_>,
    ) -> Result<ChangedSpeech, ProviderFailure> {
        (**self).isolate(key, request)
    }
}

/// Splits `text` into parts of at most `max_chars` characters to read one
/// after the other, cutting where a reader would pause: at a paragraph
/// break, else after a sentence, else between words, and mid-word only for
/// a word longer than a part. Parts are byte ranges of `text`, trimmed and
/// never empty, in order.
pub fn split_for_speech(text: &str, max_chars: usize) -> Vec<Range<usize>> {
    let max_chars = max_chars.max(1);
    let mut parts = Vec::new();
    let mut start = 0;
    loop {
        start += leading_whitespace(&text[start..]);
        if start >= text.len() {
            return parts;
        }
        let rest = &text[start..];
        let end = match rest.char_indices().nth(max_chars) {
            None => text.len(),
            Some((limit, _)) => start + cut_point(&rest[..limit]),
        };
        let trimmed = text[start..end].trim_end();
        parts.push(start..start + trimmed.len());
        start = end;
    }
}

fn leading_whitespace(text: &str) -> usize {
    text.len() - text.trim_start().len()
}

/// Where to end a part that must fit in `window`: the byte just after the
/// best pause in it. Pauses in the first half are passed over, so parts do
/// not get needlessly short.
fn cut_point(window: &str) -> usize {
    let half = window.len() / 2;
    let late = |at: &usize| *at > half;
    let paragraph = window
        .rmatch_indices("\n\n")
        .map(|(at, _)| at + 1)
        .find(late);
    let sentence = || {
        window
            .char_indices()
            .zip(window.char_indices().skip(1))
            .filter(|((_, c), (_, next))| {
                matches!(c, '.' | '!' | '?' | '…' | ';') && next.is_whitespace() || *c == '\n'
            })
            .map(|((at, c), _)| at + c.len_utf8())
            .filter(late)
            .last()
    };
    let word = || {
        window
            .char_indices()
            .filter(|(_, c)| c.is_whitespace())
            .map(|(at, _)| at)
            .rfind(|at| *at > 0)
    };
    paragraph
        .or_else(sentence)
        .or_else(word)
        .unwrap_or(window.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WordTimings;

    fn heard(words: &[(&str, u64, u64)]) -> Vec<HeardWord> {
        words
            .iter()
            .map(|(text, start, end)| HeardWord {
                text: (*text).to_owned(),
                start: Duration::from_millis(*start),
                end: Duration::from_millis(*end),
            })
            .collect()
    }

    fn word_times(text: &str, alignment: &Alignment) -> Vec<(String, u64, u64)> {
        WordTimings::from_alignment(text, alignment)
            .as_slice()
            .iter()
            .map(|word| {
                (
                    text[word.text.clone()].to_owned(),
                    word.start.as_millis() as u64,
                    word.end.as_millis() as u64,
                )
            })
            .collect()
    }

    #[test]
    fn heard_words_time_every_character_of_the_text() {
        let text = "Hello there, world.";
        let alignment = align_heard(
            text,
            &heard(&[
                ("hello", 100, 500),
                ("there", 600, 1000),
                ("world", 1200, 1600),
            ]),
        )
        .unwrap();
        let joined: String = alignment.chars.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(joined, text);
        assert!(
            alignment
                .chars
                .windows(2)
                .all(|pair| pair[0].start <= pair[1].start && pair[0].end <= pair[1].end)
        );
        assert_eq!(
            word_times(text, &alignment),
            [
                ("Hello".to_owned(), 100, 500),
                ("there,".to_owned(), 600, 1000),
                ("world.".to_owned(), 1200, 1600),
            ]
        );
        assert_eq!(alignment.end(), Duration::from_millis(1600));
    }

    #[test]
    fn a_word_heard_otherwise_takes_the_time_between_its_neighbours() {
        let text = "It costs 20 dollars today and tomorrow.";
        let alignment = align_heard(
            text,
            &heard(&[
                ("It", 0, 100),
                ("costs", 100, 400),
                ("twenty", 450, 800),
                ("dollars", 850, 1200),
                ("today", 1250, 1500),
                ("and", 1500, 1600),
                ("tomorrow.", 1650, 2000),
            ]),
        )
        .unwrap();
        let times = word_times(text, &alignment);
        assert_eq!(times[2], ("20".to_owned(), 400, 850));
        assert_eq!(times[3], ("dollars".to_owned(), 850, 1200));
    }

    #[test]
    fn a_heard_phrase_shares_its_time_among_its_words() {
        let text = "New York is big";
        let alignment = align_heard(
            text,
            &heard(&[
                ("New York", 0, 1000),
                ("is", 1000, 1200),
                ("big", 1300, 1500),
            ]),
        )
        .unwrap();
        let times = word_times(text, &alignment);
        assert_eq!(times[0], ("New".to_owned(), 0, 500));
        assert_eq!(times[1], ("York".to_owned(), 500, 1000));
    }

    #[test]
    fn a_reading_that_does_not_follow_the_text_fails_with_its_coverage() {
        let text = "One two three four five six seven eight nine ten.";
        let said = heard(&[("one", 0, 100), ("two", 100, 200), ("hello", 200, 300)]);
        let coverage = align_heard(text, &said).unwrap_err();
        assert_eq!(coverage, script_coverage(text, &said));
        assert!(coverage < MIN_SCRIPT_COVERAGE);
        assert!(align_heard(text, &[]).is_err());
    }

    fn parts(text: &str, max: usize) -> Vec<&str> {
        split_for_speech(text, max)
            .into_iter()
            .map(|range| &text[range])
            .collect()
    }

    #[test]
    fn a_short_text_is_one_trimmed_part() {
        assert_eq!(parts("  Hello there.\n", 100), ["Hello there."]);
        assert!(parts(" \n ", 100).is_empty());
    }

    #[test]
    fn long_texts_break_at_paragraphs_first() {
        let text = "One two three. Four five.\n\nSix seven eight. Nine.";
        assert_eq!(
            parts(text, 30),
            ["One two three. Four five.", "Six seven eight. Nine."]
        );
    }

    #[test]
    fn then_after_sentences_then_between_words() {
        assert_eq!(
            parts("Alpha beta. Gamma delta epsilon.", 20),
            ["Alpha beta.", "Gamma delta epsilon."]
        );
        assert_eq!(
            parts("alpha beta gamma delta", 12),
            ["alpha beta", "gamma delta"]
        );
    }

    #[test]
    fn a_word_longer_than_a_part_is_cut() {
        assert_eq!(parts("abcdefghij", 4), ["abcd", "efgh", "ij"]);
    }

    #[test]
    fn limits_count_characters_not_bytes_and_parts_cover_the_text() {
        let text = "Ação é ótima. Coração não pára. Já são três.";
        let split = parts(text, 16);
        assert!(split.iter().all(|p| p.chars().count() <= 16), "{split:?}");
        assert_eq!(split.join(" "), text);
        assert_eq!(split[0], "Ação é ótima.");
    }

    #[test]
    fn early_pauses_do_not_make_tiny_parts() {
        let text = "Hi. A long sentence that keeps going on and on";
        let split = parts(text, 30);
        assert_ne!(split[0], "Hi.", "{split:?}");
        assert!(split.iter().all(|p| p.chars().count() <= 30));
    }

    #[test]
    fn appending_shifts_times_and_separates_words() {
        let timing = |text: &str, start: u64, end: u64| CharTiming {
            text: text.into(),
            start: Duration::from_millis(start),
            end: Duration::from_millis(end),
        };
        let mut first = Alignment {
            chars: vec![timing("a", 0, 100)],
        };
        let second = Alignment {
            chars: vec![timing("b", 0, 50)],
        };
        first.append(&second, Duration::from_millis(400));
        assert_eq!(
            first.chars,
            [
                timing("a", 0, 100),
                timing(" ", 400, 400),
                timing("b", 400, 450)
            ]
        );
        assert_eq!(first.end(), Duration::from_millis(450));
        assert_eq!(Alignment::default().end(), Duration::ZERO);
    }
}
