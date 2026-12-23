//! Soundtracks (#714, `docs/spec/highlights.md`, *Sound*): music kept for
//! highlights, imported or composed once and laid under as many of them as
//! the user likes.
//!
//! A soundtrack is the profile's, not a video's. Each video it is laid
//! under takes a copy of its own, so removing the soundtrack later changes
//! no video.

use std::fmt;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::{MUSIC_SHORT_BY, ProfileId, Provider, RepositoryError, may_sing};

uuid_id!(
    /// Identifies a soundtrack.
    SoundtrackId
);

/// The largest file taken as a soundtrack: over half an hour of a good MP3,
/// or four minutes uncompressed. It is kept with Bardo's records, which
/// every backup carries.
pub const MAX_SOUNDTRACK_BYTES: u64 = 40 * 1024 * 1024;

/// The longest name of a soundtrack, in characters.
pub const SOUNDTRACK_NAME_LIMIT: usize = 60;

/// How a soundtrack that was not imported came to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposedFrom {
    pub provider: Provider,
    pub model: String,
    pub prompt: String,
    /// The length asked for.
    pub length: Duration,
    /// What the provider wrote beside the audio
    /// ([`crate::ComposedMusic::structure`]).
    pub structure: Option<String>,
}

/// Music kept to lay under highlights; its sound is read apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Soundtrack {
    pub id: SoundtrackId,
    pub owner: ProfileId,
    pub name: String,
    /// The ending of its file's name, with no dot.
    pub extension: String,
    pub duration: Duration,
    /// `None` for one the user imported.
    pub composed: Option<ComposedFrom>,
    /// When the user first played it; `None` until then.
    pub heard_at: Option<SystemTime>,
    pub added_at: SystemTime,
}

impl Soundtrack {
    /// Whether what its provider wrote says it sings.
    pub fn may_have_vocals(&self) -> bool {
        self.composed
            .as_ref()
            .and_then(|composed| composed.structure.as_deref())
            .is_some_and(may_sing)
    }

    /// Whether it came back shorter than it was asked for.
    pub fn is_short(&self) -> bool {
        self.composed.as_ref().is_some_and(|composed| {
            self.duration + MUSIC_SHORT_BY.min(composed.length / 10) < composed.length
        })
    }

    /// Whether the user must play it before it goes under a highlight: only
    /// an ear can tell whether it sings (ADR-0061).
    pub fn must_be_heard(&self) -> bool {
        self.may_have_vocals() && self.heard_at.is_none()
    }
}

/// `name` as a soundtrack is called: one line, cut to what fits; `None`
/// when nothing is left of it.
pub fn soundtrack_name(name: &str) -> Option<String> {
    let line: String = name
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let name: String = line.chars().take(SOUNDTRACK_NAME_LIMIT).collect();
    let name = name.trim_end().to_owned();
    (!name.is_empty()).then_some(name)
}

/// Why a soundtrack was not removed.
#[derive(Debug)]
pub enum SoundtrackKept {
    /// A video still to be made takes its copy of it.
    Awaited,
    Repository(RepositoryError),
}

impl fmt::Display for SoundtrackKept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SoundtrackKept::Awaited => f.write_str("a video still to be made needs it"),
            SoundtrackKept::Repository(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for SoundtrackKept {}

impl From<RepositoryError> for SoundtrackKept {
    fn from(error: RepositoryError) -> Self {
        SoundtrackKept::Repository(error)
    }
}

/// Persistence port for soundtracks and their sound.
pub trait SoundtrackRepository: Send + Sync {
    /// The profile's soundtracks, the newest first.
    fn soundtracks(&self, owner: ProfileId) -> Result<Vec<Soundtrack>, RepositoryError>;

    fn soundtrack(&self, id: SoundtrackId) -> Result<Option<Soundtrack>, RepositoryError>;

    /// Its file, whole.
    fn soundtrack_audio(&self, id: SoundtrackId) -> Result<Option<Vec<u8>>, RepositoryError>;

    /// Keeps a new one; one already there stays as it is.
    fn add_soundtrack(&self, soundtrack: &Soundtrack, audio: &[u8]) -> Result<(), RepositoryError>;

    /// Keeps when it was first played.
    fn hear_soundtrack(&self, id: SoundtrackId, at: SystemTime) -> Result<(), RepositoryError>;

    /// Removes it, unless a video still to be made takes its copy of it.
    fn delete_soundtrack(&self, owner: ProfileId, id: SoundtrackId) -> Result<(), SoundtrackKept>;
}

impl<T: SoundtrackRepository + ?Sized> SoundtrackRepository for Arc<T> {
    fn soundtracks(&self, owner: ProfileId) -> Result<Vec<Soundtrack>, RepositoryError> {
        (**self).soundtracks(owner)
    }

    fn soundtrack(&self, id: SoundtrackId) -> Result<Option<Soundtrack>, RepositoryError> {
        (**self).soundtrack(id)
    }

    fn soundtrack_audio(&self, id: SoundtrackId) -> Result<Option<Vec<u8>>, RepositoryError> {
        (**self).soundtrack_audio(id)
    }

    fn add_soundtrack(&self, soundtrack: &Soundtrack, audio: &[u8]) -> Result<(), RepositoryError> {
        (**self).add_soundtrack(soundtrack, audio)
    }

    fn hear_soundtrack(&self, id: SoundtrackId, at: SystemTime) -> Result<(), RepositoryError> {
        (**self).hear_soundtrack(id, at)
    }

    fn delete_soundtrack(&self, owner: ProfileId, id: SoundtrackId) -> Result<(), SoundtrackKept> {
        (**self).delete_soundtrack(owner, id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn composed(structure: Option<&str>, seconds: u64) -> Soundtrack {
        Soundtrack {
            id: SoundtrackId::new(),
            owner: ProfileId::new(),
            name: "Calm".into(),
            extension: "mp3".into(),
            duration: Duration::from_secs(seconds),
            composed: Some(ComposedFrom {
                provider: Provider::Gemini,
                model: "lyria".into(),
                prompt: "calm".into(),
                length: Duration::from_secs(60),
                structure: structure.map(str::to_owned),
            }),
            heard_at: None,
            added_at: SystemTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn one_that_may_sing_is_heard_first_and_a_short_one_says_so() {
        let mut sings = composed(Some("we are the night, we are the day"), 60);
        assert!(sings.must_be_heard() && !sings.is_short());
        sings.heard_at = Some(SystemTime::UNIX_EPOCH);
        assert!(!sings.must_be_heard() && sings.may_have_vocals());
        let short = composed(Some("[Intro]\n[Theme]"), 40);
        assert!(short.is_short() && !short.must_be_heard());
        let imported = Soundtrack {
            composed: None,
            ..short
        };
        assert!(!imported.is_short() && !imported.must_be_heard());
    }

    #[test]
    fn a_name_is_one_line_that_fits() {
        assert_eq!(soundtrack_name(" Calm\n piano "), Some("Calm piano".into()));
        assert_eq!(soundtrack_name(" \u{7} "), None);
        let long = soundtrack_name(&"é".repeat(90)).unwrap();
        assert_eq!(long.chars().count(), SOUNDTRACK_NAME_LIMIT);
    }
}
