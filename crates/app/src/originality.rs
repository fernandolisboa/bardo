//! Originality and disclosure (#444, docs/spec/dossier.md *Originality and
//! disclosure*, ADR-0056 points 10 and 11): the **reuse share** of a cut
//! shown at Edit, in the render review and in the upload and export
//! reviews, with a notice above the **reuse threshold** that never
//! blocks; and the synthetic-content disclosure that a video of *Real
//! facts* turns on, with its reasons.

use std::collections::HashSet;

use bardo_domain::{
    Mark, RepositoryError, ReuseShare, ReuseThreshold, ScenePlan, StyleChoice, SyntheticReason,
    ThreeDShown, Timeline, VideoProject, VideoProjectId, reused_files, reused_models,
    synthetic_reasons,
};

use crate::Bardo;

/// A cut's reuse share as a review shows it: with the threshold above
/// which its notice shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReuseNotice {
    pub share: ReuseShare,
    pub threshold: ReuseThreshold,
}

impl ReuseNotice {
    /// The share in whole percent.
    pub fn percent(&self) -> u8 {
        self.share.percent()
    }

    /// Whether the notice shows: the share is above the threshold. It
    /// never blocks.
    pub fn over(&self) -> bool {
        self.share.over(self.threshold)
    }
}

impl Bardo {
    /// The reuse threshold Settings › Checks keeps (40% unless changed).
    pub fn reuse_threshold(&self) -> ReuseThreshold {
        self.profile.reuse_threshold
    }

    /// Sets the reuse threshold, to the nearest one the form offers.
    pub fn set_reuse_threshold(&mut self, percent: i64) -> Result<(), crate::AppError> {
        let updated = bardo_domain::UserProfile {
            reuse_threshold: ReuseThreshold::new(percent),
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        Ok(())
    }

    /// `timeline`'s reuse share, for `project`'s media: `None` when it
    /// shows nothing someone else made.
    pub(crate) fn reuse_of(
        &self,
        project: VideoProjectId,
        timeline: &Timeline,
    ) -> Result<Option<ReuseNotice>, RepositoryError> {
        let assets = self.media_assets.media_assets(project)?;
        let rights = self.media_rights.media_rights(project)?;
        let mut reused = reused_files(&assets, &rights);
        if let Some(plan) = self.scene_plans.scene_plan(project)? {
            reused.extend(reused_models(&ThreeDShown::of_plan(&plan)));
        }
        let share = ReuseShare::of(timeline, &reused);
        // Under half a percent reads 0%: nothing is shown.
        Ok((share.percent() > 0).then_some(ReuseNotice {
            share,
            threshold: self.profile.reuse_threshold,
        }))
    }

    /// Whether `project`'s look reads as a photograph, for its drawn
    /// scenes: a catalog style that is photographic, a learned look, or a
    /// look from the channel's notes, which Bardo cannot tell.
    pub(crate) fn photographic_look(
        &self,
        project: &VideoProject,
    ) -> Result<bool, RepositoryError> {
        Ok(match self.video_look(project)?.choice() {
            // A learned look's line, like the notes, Bardo cannot tell.
            None | Some(StyleChoice::FromNotes) => true,
            Some(StyleChoice::Catalog(style)) => style.is_photographic(),
        })
    }

    /// Why `timeline` turns the synthetic-content disclosure on in
    /// `project`: a video whose dossier uses *Real facts*, or a highlight
    /// with a changed voice, a dub or a realistic narrator; empty for any other.
    pub(crate) fn synthetic_reasons_of(
        &self,
        project: &VideoProject,
        timeline: &Timeline,
        plan: Option<&ScenePlan>,
    ) -> Result<Vec<SyntheticReason>, RepositoryError> {
        // The people of a highlight speak for themselves, unless their
        // voice was changed (#714) or a narrator speaks too (#715); nothing
        // in it is drawn.
        if project.is_highlight() {
            let mut reasons: Vec<_> = self.synthetic_voice(project.id)?.into_iter().collect();
            if self.narrated_realistically(project.id, timeline)? {
                reasons.push(SyntheticReason::NarratedPart);
            }
            return Ok(reasons);
        }
        let real_facts = self
            .dossiers
            .dossier(project.id)?
            .is_some_and(|dossier| dossier.marks().uses(Mark::Fact));
        if !real_facts {
            return Ok(Vec::new());
        }
        let derived: HashSet<String> = self
            .media_rights
            .media_rights(project.id)?
            .derived
            .into_iter()
            .map(|link| link.file)
            .collect();
        Ok(synthetic_reasons(
            true,
            timeline,
            plan,
            self.photographic_look(project)?,
            &derived,
        ))
    }
}
