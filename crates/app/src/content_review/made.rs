//! What the reviews of the things made for a video's scenes share: its
//! pictures (#791) and its clips (#792).

use std::collections::HashSet;
use std::time::SystemTime;

use bardo_domain::{
    FindingWeight, Job, JobFailure, ProjectFiles, ReviewHeld, ReviewedThing, VideoProjectId,
};

use super::ReviewView;
use crate::costs::SpendEstimate;
use crate::{Bardo, SceneError};

/// A picture as the reviewer gets it, or why it has none.
pub(super) fn read_small(
    files: &dyn ProjectFiles,
    project: VideoProjectId,
    file: &str,
    side: u32,
) -> Result<Vec<u8>, String> {
    let bytes = files
        .read(project, file)
        .map_err(|error| format!("{file} could not be read: {error}"))?;
    bardo_media::bounded_jpeg(&bytes, side).map_err(|error| format!("{file}: {error}"))
}

/// How a run ends whose batches failed with `failed`, each apart from the
/// others: as the first did, saying them all.
pub(super) fn all_failed(failed: &[JobFailure]) -> Result<(), JobFailure> {
    match failed.first() {
        None => Ok(()),
        Some(first) => Err(JobFailure::new(
            first.kind,
            failed
                .iter()
                .map(|failure| failure.detail.as_str())
                .collect::<Vec<_>>()
                .join(" | "),
        )),
    }
}

/// A picture or a clip, and what its review said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MadeReview {
    /// What the review is kept of: for a final shown with the review of
    /// its draft, the draft.
    pub thing: ReviewedThing,
    /// Whether it waits for the user beside the one in use.
    pub pending: bool,
    /// Whether it was its draft that was read: a final is the same clip,
    /// so it is not read again by itself.
    pub on_draft: bool,
    /// `None` until it is read.
    pub review: Option<ReviewView>,
}

impl MadeReview {
    /// How many notes on it are open.
    pub fn open(&self) -> usize {
        self.review.as_ref().map_or(0, |review| review.open.len())
    }

    /// How many of them are serious.
    pub fn serious(&self) -> usize {
        self.review.as_ref().map_or(0, |review| {
            review
                .open
                .iter()
                .filter(|finding| finding.weight == FindingWeight::Serious)
                .count()
        })
    }

    /// Whether one of them is serious.
    pub fn is_serious(&self) -> bool {
        self.serious() > 0
    }
}

/// The reviews of a video's pictures or of its clips, as its stages show
/// them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MadeReviews {
    /// For each scene, those a review reads: the one that waits for the
    /// user first, then the one in use.
    pub scenes: Vec<Vec<MadeReview>>,
    /// The bridges that wait on their cuts in the editor, read with the
    /// clips; none for pictures.
    pub bridges: Vec<MadeReview>,
    /// What reading those not read yet costs or, once all are, reading them
    /// all again; `None` with nothing to read.
    pub estimate: Option<SpendEstimate>,
    /// The latest review job, while it is at work or ended on something the
    /// video still has.
    pub job: Option<Job>,
    /// Why the review that was to follow the work did not start.
    pub held: Option<ReviewHeld>,
    /// Whether the estimates of that work hold the review that follows it
    /// by itself.
    pub follows: bool,
}

impl MadeReviews {
    /// Each thing once: a draft and its final share a review.
    fn all(&self) -> impl Iterator<Item = &MadeReview> {
        let mut seen = HashSet::new();
        self.scenes
            .iter()
            .flatten()
            .chain(&self.bridges)
            .filter(move |one| seen.insert(one.thing.name.as_str()))
    }

    /// How many there are to read.
    pub fn count(&self) -> usize {
        self.all().count()
    }

    /// How many were not read yet.
    pub fn unread(&self) -> usize {
        self.all().filter(|one| one.review.is_none()).count()
    }

    /// How many notes are open, over all of them.
    pub fn open(&self) -> usize {
        self.all().map(MadeReview::open).sum()
    }

    /// What there is to say of scene `index` on its row and its card: the
    /// open notes of the one shown there, which is the one that waits for
    /// the user when there is one.
    pub fn to_look_at(&self, index: usize) -> usize {
        self.shown(index).map_or(0, MadeReview::open)
    }

    /// How many of those notes are serious.
    pub fn serious_to_look_at(&self, index: usize) -> usize {
        self.shown(index).map_or(0, MadeReview::serious)
    }

    fn shown(&self, index: usize) -> Option<&MadeReview> {
        self.scenes.get(index)?.first()
    }

    /// How many scenes have a serious note to look at.
    pub fn scenes_serious(&self) -> usize {
        (0..self.scenes.len())
            .filter(|&index| self.serious_to_look_at(index) > 0)
            .count()
    }

    /// How many scenes have something to look at.
    pub fn scenes_to_look_at(&self) -> usize {
        (0..self.scenes.len())
            .filter(|&index| self.to_look_at(index) > 0)
            .count()
    }

    /// How many bridges have something to look at.
    pub fn bridges_to_look_at(&self) -> usize {
        self.bridges.iter().filter(|one| one.open() > 0).count()
    }

    /// How many of those bridges have a serious note.
    pub fn bridges_serious(&self) -> usize {
        self.bridges.iter().filter(|one| one.is_serious()).count()
    }

    /// The scenes whose one in use has a serious note open: for a picture,
    /// the one that would be animated.
    pub fn serious(&self) -> Vec<usize> {
        self.scenes
            .iter()
            .enumerate()
            .filter(|(_, made)| made.iter().any(|one| !one.pending && one.is_serious()))
            .map(|(index, _)| index)
            .collect()
    }
}

impl Bardo {
    /// Puts finding `index` of the review of `thing`, a picture or a clip,
    /// aside, or back. `false` when that review is no longer the one kept.
    pub fn dismiss_made_finding(
        &self,
        thing: &ReviewedThing,
        reviewed_at: SystemTime,
        index: usize,
        dismissed: bool,
    ) -> Result<bool, SceneError> {
        self.scenes_project(thing.project)?;
        Ok(self
            .reviews
            .dismiss_finding(thing, reviewed_at, index, dismissed)?)
    }
}
