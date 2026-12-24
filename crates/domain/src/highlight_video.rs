//! A highlight as a video of its own (#709, `docs/spec/highlights.md`,
//! *Making highlights*): what the video holds of the highlight and of its
//! source, copied when it is made, so it lives on without either; and
//! where it shows whom the source is credited to.
//!
//! The credit follows the source's until the user gives the video one of
//! its own. Nothing here asks for one: a video with no credit, or with
//! every place of it off, is as good as any other.

use std::sync::Arc;

use crate::{
    CaptionLanguage, CreditField, HighlightFrame, HighlightId, HighlightMaking, NarratedPart,
    ProfileId, RepositoryError, SoundtrackId, SourceCredit, SourceRange, SourceVideoId, Touches,
    VideoProject, VideoProjectId, VideoSettings, VoiceOrder,
};

/// Whom a highlight's video credits, as text; empty where nothing is said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VideoCredit {
    pub author: String,
    pub title: String,
    pub address: String,
}

impl VideoCredit {
    /// The credit as typed, each field cleaned as a source's is.
    pub fn typed(author: &str, title: &str, address: &str) -> Self {
        let line = |field: CreditField, text: &str| field.line(text).unwrap_or_default();
        Self {
            author: line(CreditField::Author, author),
            title: line(CreditField::Title, title),
            address: line(CreditField::Address, address),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.author.is_empty() && self.title.is_empty() && self.address.is_empty()
    }
}

impl From<&SourceCredit> for VideoCredit {
    fn from(credit: &SourceCredit) -> Self {
        let text = |field| credit.text(field).to_owned();
        Self {
            author: text(CreditField::Author),
            title: text(CreditField::Title),
            address: text(CreditField::Address),
        }
    }
}

/// How long a highlight shows its credit over the picture.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum OnScreenCredit {
    Off,
    /// Its first [`ON_SCREEN_START`].
    #[default]
    Start,
    Throughout,
}

/// How long *the first seconds* are.
pub const ON_SCREEN_START: std::time::Duration = std::time::Duration::from_secs(5);

impl OnScreenCredit {
    pub const ALL: [OnScreenCredit; 3] = [
        OnScreenCredit::Off,
        OnScreenCredit::Start,
        OnScreenCredit::Throughout,
    ];

    pub fn code(self) -> &'static str {
        match self {
            OnScreenCredit::Off => "off",
            OnScreenCredit::Start => "start",
            OnScreenCredit::Throughout => "throughout",
        }
    }

    /// The choice stored as `code`; one a newer Bardo wrote reads as the
    /// one a video starts with.
    pub fn from_code_or_default(code: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|choice| choice.code() == code)
            .unwrap_or_default()
    }
}

/// Where a highlight's video shows its credit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreditPlaces {
    /// In each post's text.
    pub in_text: bool,
    pub on_screen: OnScreenCredit,
    /// On a card the video ends on.
    pub card: bool,
}

impl Default for CreditPlaces {
    fn default() -> Self {
        Self {
            in_text: true,
            on_screen: OnScreenCredit::default(),
            card: false,
        }
    }
}

/// What a video that is a highlight holds of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightVideo {
    pub project: VideoProjectId,
    pub owner: ProfileId,
    /// The highlight it was made from; `None` once that is gone.
    pub highlight: Option<HighlightId>,
    /// The source it came from; `None` once that is gone, or has another
    /// file in its place.
    pub source: Option<SourceVideoId>,
    /// What the source's file is called.
    pub source_file: String,
    /// The stretch, in the source's time.
    pub stretch: SourceRange,
    /// The line that opens it on screen; empty for none.
    pub opening: String,
    pub credit: VideoCredit,
    /// The credit is the video's own: the source's no longer reaches it.
    pub own_credit: bool,
    pub places: CreditPlaces,
    /// How its first cut fills a 9:16 frame (#711).
    pub frame: HighlightFrame,
    /// Whether its first cut shows captions.
    pub captions: bool,
    /// The other language its first cut shows them in (#718).
    pub language: CaptionLanguage,
    /// The text and rhythm of its first cut (#713).
    pub touches: Touches,
    /// What its making does to the voice (#714); `None` leaves it as
    /// filmed.
    pub voice: Option<VoiceOrder>,
    /// The soundtrack under it, while that is kept.
    pub soundtrack: Option<SoundtrackId>,
    /// Its own copy of the soundtrack, among the video's media; `None` until
    /// it has it.
    pub soundtrack_file: Option<String>,
}

/// Persistence port for the videos made from highlights.
pub trait HighlightVideoRepository: Send + Sync {
    /// What `project` holds of its highlight; `None` for any other video.
    fn highlight_video(
        &self,
        project: VideoProjectId,
    ) -> Result<Option<HighlightVideo>, RepositoryError>;

    /// The videos made from the highlights of `source`.
    fn highlight_videos_of(
        &self,
        source: SourceVideoId,
    ) -> Result<Vec<HighlightVideo>, RepositoryError>;

    /// Creates `project` and what it holds of its highlight, both or
    /// neither. A loose video comes with its settings and the folder its
    /// own goes in, one of a batch with what the batch remembers of it, and
    /// `parts` with what a narrator is to say around it.
    /// Refused when the highlight has a video already.
    fn start_highlight_video(
        &self,
        project: &VideoProject,
        loose: Option<(&VideoSettings, &std::path::Path)>,
        video: &HighlightVideo,
        making: Option<&HighlightMaking>,
        parts: &[NarratedPart],
    ) -> Result<bool, RepositoryError>;

    /// Saves the credit and its places, and nothing else: a source's credit
    /// corrected meanwhile stays when the video follows it.
    fn save_highlight_credit(&self, video: &HighlightVideo) -> Result<(), RepositoryError>;

    /// Saves which soundtrack plays under the video, and the video's copy
    /// of it.
    fn save_highlight_soundtrack(
        &self,
        project: VideoProjectId,
        soundtrack: Option<SoundtrackId>,
        file: Option<&str>,
    ) -> Result<(), RepositoryError>;
}

impl<T: HighlightVideoRepository + ?Sized> HighlightVideoRepository for Arc<T> {
    fn highlight_video(
        &self,
        project: VideoProjectId,
    ) -> Result<Option<HighlightVideo>, RepositoryError> {
        (**self).highlight_video(project)
    }

    fn highlight_videos_of(
        &self,
        source: SourceVideoId,
    ) -> Result<Vec<HighlightVideo>, RepositoryError> {
        (**self).highlight_videos_of(source)
    }

    fn start_highlight_video(
        &self,
        project: &VideoProject,
        loose: Option<(&VideoSettings, &std::path::Path)>,
        video: &HighlightVideo,
        making: Option<&HighlightMaking>,
        parts: &[NarratedPart],
    ) -> Result<bool, RepositoryError> {
        (**self).start_highlight_video(project, loose, video, making, parts)
    }

    fn save_highlight_credit(&self, video: &HighlightVideo) -> Result<(), RepositoryError> {
        (**self).save_highlight_credit(video)
    }

    fn save_highlight_soundtrack(
        &self,
        project: VideoProjectId,
        soundtrack: Option<SoundtrackId>,
        file: Option<&str>,
    ) -> Result<(), RepositoryError> {
        (**self).save_highlight_soundtrack(project, soundtrack, file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CreditOrigin;

    #[test]
    fn a_credit_is_copied_from_the_source_with_what_the_user_cleared_left_empty() {
        let mut source = SourceCredit::default();
        source.restore(CreditField::Author, "Ana Reis", CreditOrigin::Link);
        source.restore(CreditField::Title, "", CreditOrigin::Typed);
        let credit = VideoCredit::from(&source);
        assert_eq!(credit, VideoCredit::typed(" Ana Reis ", "", ""));
        assert!(!credit.is_empty());
        assert!(VideoCredit::from(&SourceCredit::default()).is_empty());
    }

    #[test]
    fn a_video_starts_with_its_credit_in_the_text_and_for_the_first_seconds() {
        let places = CreditPlaces::default();
        assert!(places.in_text && !places.card);
        assert_eq!(places.on_screen, OnScreenCredit::Start);
        for choice in OnScreenCredit::ALL {
            assert_eq!(OnScreenCredit::from_code_or_default(choice.code()), choice);
        }
        assert_eq!(
            OnScreenCredit::from_code_or_default("sideways"),
            OnScreenCredit::Start
        );
    }
}
