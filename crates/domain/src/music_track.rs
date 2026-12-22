//! Generated music (#169, ADR-0015): Bardo makes the video's music from
//! its music prompt (`crate::MusicPrompt`). A music provider (ElevenLabs
//! Music) composes an instrumental track as long as the narration; the
//! track arrives for review, and the one the user chooses plays on the
//! music track from the start of the cut.
//!
//! Each track is also a media asset of the project (`crate::MediaAsset`,
//! source `Generated`), so the editor plays, proxies and renders it like
//! an imported file. A track in review is not in the media bin yet: only
//! a chosen one can be placed by hand.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::{
    ApiKey, JobId, MediaAsset, MediaAssetId, ProfileId, Provider, ProviderFailure, RepositoryError,
    VideoProjectId,
};

/// The shortest track a provider composes.
pub const MIN_MUSIC_LENGTH: Duration = Duration::from_secs(3);
/// The longest track a provider composes in one go.
pub const MAX_MUSIC_LENGTH: Duration = Duration::from_secs(600);
/// How much shorter than asked a track may be before its review marks it
/// *shorter than the video* (#574): a provider that takes the length from
/// the prompt lands within a few seconds of it. A very short video
/// tolerates a tenth of its length instead.
pub const MUSIC_SHORT_BY: Duration = Duration::from_secs(5);
/// How long a track cut to the video's end takes to fade out (#574).
pub const MUSIC_FIT_FADE: Duration = Duration::from_secs(2);

/// The length of the track for a narration of `narration`: as long as it,
/// within what a provider composes. Whole milliseconds, as providers take.
pub fn music_length(narration: Duration) -> Duration {
    let millis = narration.as_millis().min(u128::from(u64::MAX)) as u64;
    Duration::from_millis(millis).clamp(MIN_MUSIC_LENGTH, MAX_MUSIC_LENGTH)
}

/// What to compose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicRequest {
    /// The music prompt as the user left it.
    pub prompt: String,
    /// Within [`MIN_MUSIC_LENGTH`] and [`MAX_MUSIC_LENGTH`].
    pub length: Duration,
}

/// The composed track: always instrumental, since the narration plays
/// over it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposedMusic {
    /// MP3 audio.
    pub audio: Vec<u8>,
    /// The model that composed it, as the provider names it.
    pub model: String,
    /// What the provider wrote about the track beside the audio, as it
    /// wrote it: Lyria always sends the song's structure, and sung lines
    /// in it mean the track may have vocals. `None` when the provider
    /// sends nothing (ElevenLabs).
    pub structure: Option<String>,
}

/// Composes music. Calls the network and blocks, so it runs inside a job.
pub trait MusicGenerator: Send + Sync {
    /// The provider whose key it needs and whose prices it is billed at.
    fn provider(&self) -> Provider;

    /// The longest track it is asked for: a narration longer than this is
    /// not offered to it (#574). Most compose up to [`MAX_MUSIC_LENGTH`].
    fn longest(&self) -> Duration {
        MAX_MUSIC_LENGTH
    }

    fn compose(
        &self,
        key: &ApiKey,
        request: &MusicRequest,
    ) -> Result<ComposedMusic, ProviderFailure>;
}

impl<T: MusicGenerator + ?Sized> MusicGenerator for Arc<T> {
    fn provider(&self) -> Provider {
        (**self).provider()
    }

    fn longest(&self) -> Duration {
        (**self).longest()
    }

    fn compose(
        &self,
        key: &ApiKey,
        request: &MusicRequest,
    ) -> Result<ComposedMusic, ProviderFailure> {
        (**self).compose(key, request)
    }
}

/// A track Bardo made for a project, and where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicTrack {
    /// The media asset it is; its file is the track's audio.
    pub asset: MediaAssetId,
    pub project: VideoProjectId,
    pub owner: ProfileId,
    pub provider: Provider,
    pub model: String,
    /// The prompt it was composed from.
    pub prompt: String,
    /// The length asked for.
    pub length: Duration,
    /// The job that made it.
    pub job: Option<JobId>,
    pub generated_at: SystemTime,
    /// When the user chose it for the cut; `None` while it waits for
    /// review.
    pub chosen_at: Option<SystemTime>,
    /// What the provider wrote beside the audio ([`ComposedMusic::structure`]).
    pub structure: Option<String>,
    /// When the user first played it; `None` until then.
    pub heard_at: Option<SystemTime>,
}

impl MusicTrack {
    pub fn in_review(&self) -> bool {
        self.chosen_at.is_none()
    }

    /// Whether what the provider wrote says the track sings.
    pub fn may_have_vocals(&self) -> bool {
        self.structure.as_deref().is_some_and(may_sing)
    }

    /// Whether a track that lasts `duration` falls short of the length
    /// asked by more than [`MUSIC_SHORT_BY`] (or a tenth of it, if less).
    pub fn is_short(&self, duration: Duration) -> bool {
        duration + MUSIC_SHORT_BY.min(self.length / 10) < self.length
    }

    /// Whether the user must play it before choosing it: a track that may
    /// sing is paid for, so it is kept, but only an ear can tell (#574).
    pub fn must_be_heard(&self) -> bool {
        self.may_have_vocals() && self.heard_at.is_none()
    }
}

/// Whether a provider's text about a track says it sings. Lyria writes
/// either the song's lyrics or a JSON description of its structure
/// (Google's music guide, read on 2026-12-14): lyrics, a JSON part that
/// says it has vocals or carries lyrics, or anything Bardo cannot read
/// as a structure, count as singing; a track is never taken for
/// instrumental on a guess. Lyria 4 may write a plan of labelled sections
/// instead (the guide of 2026-12-22 shows no sample): section labels and
/// times with no other words are a structure.
pub fn may_sing(text: &str) -> bool {
    let text = text.trim();
    if text.is_empty() {
        return false;
    }
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(text) {
        return json_sings(&value);
    }
    text.split("\n\n")
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .any(|part| {
            serde_json::from_str::<serde_json::Value>(part).map_or_else(
                |_| !part.lines().all(is_section_label),
                |value| json_sings(&value),
            )
        })
}

/// What a song's sections are called.
const SECTIONS: [&str; 24] = [
    "a",
    "b",
    "c",
    "bars",
    "break",
    "breakdown",
    "bridge",
    "build",
    "buildup",
    "chorus",
    "coda",
    "drop",
    "ending",
    "hook",
    "instrumental",
    "interlude",
    "intro",
    "main",
    "outro",
    "part",
    "section",
    "solo",
    "theme",
    "verse",
];

/// Whether `line` only labels a section: `[Intro]`, `[0:00 - 0:12] Theme`,
/// `Verse 1:`. Text in brackets is a label unless it speaks of a voice;
/// outside them only times and section names are, and a bare word with
/// nothing to mark it as a label may be sung.
fn is_section_label(line: &str) -> bool {
    let mut outside = String::new();
    let mut label = String::new();
    let mut in_label = false;
    for character in line.chars() {
        match character {
            '[' if !in_label => in_label = true,
            ']' if in_label => {
                in_label = false;
                if speaks_of_a_voice(&label) {
                    return false;
                }
                label.clear();
                outside.push(' ');
            }
            _ if in_label => label.push(character),
            _ => outside.push(character),
        }
    }
    let marked = line.contains(|c: char| c.is_ascii_digit() || "[:#*".contains(c));
    !in_label
        && (marked || line.trim().is_empty())
        && outside
            .split(|c: char| !c.is_alphabetic())
            .filter(|word| !word.is_empty())
            .all(|word| SECTIONS.contains(&word.to_lowercase().as_str()))
}

/// Whether a section's label says someone sings in it.
fn speaks_of_a_voice(label: &str) -> bool {
    let label = label.to_lowercase();
    vocals_field_sings(&serde_json::Value::String(label.clone()))
        && [
            "vocal", "voice", "sing", "sung", "choir", "lyric", "rap", "hum",
        ]
        .iter()
        .any(|word| label.contains(word))
}

/// Whether a structure description says the song sings: a vocals field
/// that is `true` or names a voice, or lyrics with words in them, anywhere
/// in it. Keys are matched on whole words (`vocals`, `has_vocals`,
/// `singer`), so `rising` or `closing` say nothing.
fn json_sings(value: &serde_json::Value) -> bool {
    use serde_json::Value;
    let has_words = |value: &Value| match value {
        Value::String(text) => !text.trim().is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Null | Value::Bool(false) => false,
        _ => true,
    };
    match value {
        Value::Object(fields) => fields.iter().any(|(name, field)| {
            let words = key_words(name);
            if words.iter().any(|word| word.starts_with("lyric")) {
                has_words(field)
            } else if words.iter().any(|word| {
                word.starts_with("vocal")
                    || matches!(
                        word.as_str(),
                        "sing" | "sings" | "singer" | "singers" | "singing"
                    )
            }) {
                vocals_field_sings(field)
            } else {
                json_sings(field)
            }
        }),
        Value::Array(items) => items.iter().any(json_sings),
        _ => false,
    }
}

/// Whether the value of a vocals field says there are vocals.
fn vocals_field_sings(field: &serde_json::Value) -> bool {
    use serde_json::Value;
    match field {
        Value::Bool(sings) => *sings,
        Value::Null => false,
        Value::Number(number) => number.as_f64().is_some_and(|number| number != 0.0),
        Value::String(text) => {
            let text = text.trim().to_ascii_lowercase();
            !matches!(
                text.as_str(),
                "" | "none"
                    | "false"
                    | "no"
                    | "0"
                    | "off"
                    | "n/a"
                    | "na"
                    | "absent"
                    | "instrumental"
                    | "no vocals"
                    | "no vocal"
                    | "without vocals"
            )
        }
        Value::Object(fields) => {
            json_sings(field)
                || fields
                    .values()
                    .any(|value| matches!(value, Value::Bool(true)))
        }
        Value::Array(items) => {
            json_sings(field)
                || items
                    .iter()
                    .any(|item| matches!(item, Value::String(text) if !text.trim().is_empty()))
        }
    }
}

/// A key's words, lower case: split on anything not a letter or digit and
/// before an upper-case letter (`hasVocals` → `has`, `vocals`).
fn key_words(name: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    for character in name.chars() {
        if (!character.is_alphanumeric() || character.is_uppercase()) && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        if character.is_alphanumeric() {
            word.extend(character.to_lowercase());
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

/// A project's tracks, as stored.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MusicTracks(Vec<MusicTrack>);

impl MusicTracks {
    pub fn new(tracks: Vec<MusicTrack>) -> Self {
        Self(tracks)
    }

    pub fn all(&self) -> &[MusicTrack] {
        &self.0
    }

    /// The track the cut plays: the one chosen last.
    pub fn in_use(&self) -> Option<&MusicTrack> {
        self.0
            .iter()
            .filter(|track| track.chosen_at.is_some())
            .max_by_key(|track| track.chosen_at)
    }

    /// The newest track waiting for review.
    pub fn in_review(&self) -> Option<&MusicTrack> {
        self.0
            .iter()
            .filter(|track| track.in_review())
            .max_by_key(|track| track.generated_at)
    }

    /// The track `job` made.
    pub fn made_by(&self, job: JobId) -> Option<&MusicTrack> {
        self.0.iter().find(|track| track.job == Some(job))
    }

    pub fn get(&self, asset: MediaAssetId) -> Option<&MusicTrack> {
        self.0.iter().find(|track| track.asset == asset)
    }

    /// Whether `asset` is a track still waiting for review, which stays out
    /// of the media bin.
    pub fn holds_back(&self, asset: MediaAssetId) -> bool {
        self.get(asset).is_some_and(MusicTrack::in_review)
    }
}

/// Persistence port for generated tracks. A track and its media asset are
/// saved and removed together.
pub trait MusicTrackRepository: Send + Sync {
    fn music_tracks(&self, project: VideoProjectId) -> Result<MusicTracks, RepositoryError>;

    /// Saves `track` with `asset`, the media asset it is; all or none.
    fn add_music_track(
        &self,
        track: &MusicTrack,
        asset: &MediaAsset,
    ) -> Result<(), RepositoryError>;

    /// Marks the track `asset` as chosen at `at`.
    fn choose_music_track(
        &self,
        asset: MediaAssetId,
        at: SystemTime,
    ) -> Result<(), RepositoryError>;

    /// Removes the track `asset` and its media asset; all or none.
    fn remove_music_track(&self, asset: MediaAssetId) -> Result<(), RepositoryError>;

    /// Notes that the user played the track `asset` at `at`; a track
    /// already heard keeps its first time.
    fn hear_music_track(&self, asset: MediaAssetId, at: SystemTime) -> Result<(), RepositoryError>;
}

impl<T: MusicTrackRepository + ?Sized> MusicTrackRepository for Arc<T> {
    fn music_tracks(&self, project: VideoProjectId) -> Result<MusicTracks, RepositoryError> {
        (**self).music_tracks(project)
    }

    fn add_music_track(
        &self,
        track: &MusicTrack,
        asset: &MediaAsset,
    ) -> Result<(), RepositoryError> {
        (**self).add_music_track(track, asset)
    }

    fn choose_music_track(
        &self,
        asset: MediaAssetId,
        at: SystemTime,
    ) -> Result<(), RepositoryError> {
        (**self).choose_music_track(asset, at)
    }

    fn remove_music_track(&self, asset: MediaAssetId) -> Result<(), RepositoryError> {
        (**self).remove_music_track(asset)
    }

    fn hear_music_track(&self, asset: MediaAssetId, at: SystemTime) -> Result<(), RepositoryError> {
        (**self).hear_music_track(asset, at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(generated: u64, chosen: Option<u64>) -> MusicTrack {
        let at = |secs| SystemTime::UNIX_EPOCH + Duration::from_secs(secs);
        MusicTrack {
            asset: MediaAssetId::new(),
            project: VideoProjectId::new(),
            owner: ProfileId::new(),
            provider: Provider::ElevenLabs,
            model: "music_v1".into(),
            prompt: "Calm piano".into(),
            length: Duration::from_secs(60),
            job: Some(JobId::new()),
            generated_at: at(generated),
            chosen_at: chosen.map(at),
            structure: None,
            heard_at: None,
        }
    }

    #[test]
    fn lyrics_or_a_structure_that_says_so_mean_the_track_may_sing() {
        // Lyria's structure, as its guide describes it: instrumental.
        assert!(!may_sing(
            r#"{"title": "Morning Roast", "sections": [{"name": "Intro"}], "vocals": false}"#
        ));
        assert!(!may_sing(
            r#"{"sections": [{"name": "Theme"}], "lyrics": ""}"#
        ));
        assert!(!may_sing("  "));
        // It sings: lyrics as text, or a structure that says so.
        assert!(may_sing(
            "[Verse 1]\nSteam on the window\n[Chorus]\nMorning roast"
        ));
        assert!(may_sing(r#"{"vocals": true}"#));
        // A plan of labelled sections with nothing sung in them.
        for plan in [
            "[Intro]\n[Verse 1]\n[Chorus]\n\n[Outro]",
            "[0:00 - 0:12] Intro\n[0:12 - 0:40] Theme A",
            "**Intro** (0:00-0:12)\nBridge: 0:12",
            "[Intro: soft piano, no drums]\n[No vocals]",
        ] {
            assert!(!may_sing(plan), "{plan}");
        }
        for sung in [
            "[0:12] Steam on the window",
            "[Chorus: female vocals]",
            "[Intro]\n\nBreak",
            "[Intro",
        ] {
            assert!(may_sing(sung), "{sung}");
        }
        assert!(may_sing(
            r#"{"sections": [{"name": "Verse", "lyrics": "la la"}]}"#
        ));
        assert!(may_sing(r#"{"vocals": "female, soft"}"#));
        // A structure, then lyrics: the lyrics count.
        assert!(may_sing("{\"vocals\": false}\n\nWake up, wake up"));
        assert!(!may_sing("{\"vocals\": false}\n\n{\"sections\": []}"));
        // Words that say instrumental, and keys that only look like it.
        assert!(!may_sing(r#"{"vocals": "instrumental"}"#));
        assert!(!may_sing(r#"{"vocals": "No vocals"}"#));
        assert!(!may_sing(r#"{"vocals": "n/a", "vocal_count": 0}"#));
        assert!(!may_sing(r#"{"vocals": {"present": false}}"#));
        assert!(!may_sing(
            r#"{"rising": "strings", "closing": "piano", "phrasing": "legato", "increasing": true}"#
        ));
        assert!(may_sing(r#"{"hasVocals": true}"#));
        assert!(may_sing(r#"{"vocals": {"present": true}}"#));
        assert!(may_sing(r#"{"singer": "baritone"}"#));
    }

    #[test]
    fn a_track_that_may_sing_must_be_heard_and_a_short_one_is_marked() {
        let mut lyria = track(10, None);
        assert!(!lyria.must_be_heard());
        lyria.structure = Some("Wake up, wake up".into());
        assert!(lyria.may_have_vocals() && lyria.must_be_heard());
        lyria.heard_at = Some(SystemTime::UNIX_EPOCH);
        assert!(!lyria.must_be_heard());
        // Asked for 60 s: five seconds short is still the video's length.
        assert!(!lyria.is_short(Duration::from_secs(55)));
        assert!(lyria.is_short(Duration::from_millis(54_999)));
        assert!(!lyria.is_short(Duration::from_secs(70)));
        // A 15-second video tolerates a second and a half.
        lyria.length = Duration::from_secs(15);
        assert!(!lyria.is_short(Duration::from_millis(13_500)));
        assert!(lyria.is_short(Duration::from_millis(13_499)));
    }

    #[test]
    fn the_track_is_as_long_as_the_narration_within_the_provider_s_limits() {
        assert_eq!(
            music_length(Duration::from_millis(83_456_789)),
            MAX_MUSIC_LENGTH
        );
        assert_eq!(music_length(Duration::from_millis(1_500)), MIN_MUSIC_LENGTH);
        assert_eq!(
            music_length(Duration::from_nanos(95_123_999_999)),
            Duration::from_millis(95_123)
        );
    }

    #[test]
    fn the_cut_plays_the_track_chosen_last_and_the_newest_new_one_waits() {
        let first = track(10, Some(20));
        let second = track(30, Some(40));
        let older_review = track(50, None);
        let review = track(60, None);
        let tracks = MusicTracks::new(vec![
            second.clone(),
            first.clone(),
            review.clone(),
            older_review.clone(),
        ]);
        assert_eq!(tracks.in_use(), Some(&second));
        assert_eq!(tracks.in_review(), Some(&review));
        assert!(tracks.holds_back(review.asset));
        assert!(!tracks.holds_back(first.asset));
        assert!(!tracks.holds_back(MediaAssetId::new()));
        assert_eq!(tracks.made_by(review.job.unwrap()), Some(&review));

        let none = MusicTracks::default();
        assert_eq!(none.in_use(), None);
        assert_eq!(none.in_review(), None);
    }
}
