//! The finish (#445, docs/spec/dossier.md *The finish*): how every picture
//! of a cut is graded in the preview and the render, drawn and found
//! alike, so pictures from different makers read as one video.
//!
//! A finish is a fixed set of the media sidecar's filters, the same for
//! every clip of the cut. Every finish but [`Finish::None`] also
//! **conforms** each clip: deinterlaced when its source is interlaced,
//! square pixels, then scaled and cropped to the frame by its framing at
//! the cut's frame rate (which every clip gets anyway). A clip can be
//! *kept as it is*: conformed only. A channel holds the finish its new
//! cuts start with; the cut holds the video's own, saved and undoable
//! with the rest of the edit.

use std::fmt;
use std::str::FromStr;

/// How every picture of a cut is graded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Finish {
    /// Every picture as it comes: no conform and no grade, as before
    /// finishes existed.
    #[default]
    None,
    /// Conformed only.
    Neutral,
    /// A light lift of contrast and fine grain.
    Documentary,
    /// Less colour, grain, a light vignette and a softer picture.
    Aged,
    /// More contrast, cool shadows and warm highlights.
    Cinematic,
    /// More colour and more contrast.
    Vivid,
}

impl Finish {
    pub const ALL: [Finish; 6] = [
        Finish::None,
        Finish::Neutral,
        Finish::Documentary,
        Finish::Aged,
        Finish::Cinematic,
        Finish::Vivid,
    ];

    /// The stable code it is stored under.
    pub fn code(self) -> &'static str {
        match self {
            Finish::None => "none",
            Finish::Neutral => "neutral",
            Finish::Documentary => "documentary",
            Finish::Aged => "aged",
            Finish::Cinematic => "cinematic",
            Finish::Vivid => "vivid",
        }
    }

    /// The finish stored under `code`; `None` for a code this build does
    /// not know.
    pub fn from_code(code: &str) -> Option<Finish> {
        Finish::ALL.into_iter().find(|finish| finish.code() == code)
    }

    /// Whether it conforms each clip: every finish but [`Finish::None`].
    pub fn conforms(self) -> bool {
        self != Finish::None
    }

    /// Whether it grades the picture, beyond the conform.
    pub fn grades(self) -> bool {
        !matches!(self, Finish::None | Finish::Neutral)
    }

    /// What a clip of a cut in this finish gets: the finish itself, or
    /// the conform alone ([`Finish::Neutral`]) for a clip kept as it is.
    /// Keeping a clip as it is in a cut with no finish changes nothing.
    pub fn for_clip(self, kept_as_is: bool) -> Finish {
        if kept_as_is && self.conforms() {
            Finish::Neutral
        } else {
            self
        }
    }

    /// The finish Bardo suggests for a video whose scene plan shows found
    /// media: *Documentary*, which evens drawn and found pictures out. The
    /// user applies it; nothing is set on its own. `None` when the plan
    /// has no found scene, or the cut already has a finish of its own.
    pub fn suggested(has_found_scenes: bool, current: Finish) -> Option<Finish> {
        (has_found_scenes && current == Finish::None).then_some(Finish::Documentary)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown finish: {0}")]
pub struct UnknownFinish(pub String);

impl FromStr for Finish {
    type Err = UnknownFinish;

    fn from_str(code: &str) -> Result<Self, Self::Err> {
        Finish::from_code(code).ok_or_else(|| UnknownFinish(code.to_owned()))
    }
}

impl fmt::Display for Finish {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_finish_reads_back_from_its_code() {
        for finish in Finish::ALL {
            assert_eq!(finish.code().parse::<Finish>(), Ok(finish));
            assert_eq!(finish.to_string(), finish.code());
        }
        assert_eq!(Finish::from_code("archive"), None);
        assert!("Vivid".parse::<Finish>().is_err());
    }

    #[test]
    fn only_none_leaves_the_pictures_as_they_come() {
        assert_eq!(Finish::default(), Finish::None);
        assert!(!Finish::None.conforms());
        assert!(!Finish::None.grades());
        assert!(Finish::Neutral.conforms());
        assert!(!Finish::Neutral.grades());
        for finish in [
            Finish::Documentary,
            Finish::Aged,
            Finish::Cinematic,
            Finish::Vivid,
        ] {
            assert!(finish.conforms(), "{finish}");
            assert!(finish.grades(), "{finish}");
        }
    }

    #[test]
    fn a_clip_kept_as_it_is_is_conformed_only() {
        assert_eq!(Finish::Aged.for_clip(true), Finish::Neutral);
        assert_eq!(Finish::Aged.for_clip(false), Finish::Aged);
        assert_eq!(Finish::Neutral.for_clip(true), Finish::Neutral);
        // With no finish there is nothing to keep it from.
        assert_eq!(Finish::None.for_clip(true), Finish::None);
    }

    #[test]
    fn documentary_is_suggested_for_found_scenes_on_a_cut_with_no_finish() {
        assert_eq!(
            Finish::suggested(true, Finish::None),
            Some(Finish::Documentary)
        );
        assert_eq!(Finish::suggested(false, Finish::None), None);
        // A finish the user picked is theirs.
        assert_eq!(Finish::suggested(true, Finish::Vivid), None);
        assert_eq!(Finish::suggested(true, Finish::Neutral), None);
        assert_eq!(Finish::suggested(true, Finish::Documentary), None);
    }
}
