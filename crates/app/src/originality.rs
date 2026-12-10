//! Originality and disclosure (#444, docs/spec/dossier.md *Originality and
//! disclosure*, ADR-0056 points 10 and 11): the **reuse share** of a cut
//! shown at Edit, in the render review and in the upload and export
//! reviews, with a notice above the **reuse threshold** that never
//! blocks; and the synthetic-content disclosure that a video of *Real
//! facts* turns on, with its reasons.

use std::collections::HashSet;

use bardo_domain::{
    Mark, RepositoryError, ReuseShare, ReuseThreshold, ScenePlan, StyleChoice, StyleSection,
    SyntheticReason, Timeline, VideoProject, VideoProjectId, reused_files, synthetic_reasons,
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
    /// The reuse threshold Settings › Dossier keeps (40% unless changed).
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
        let share = ReuseShare::of(timeline, &reused_files(&assets, &rights));
        Ok((!share.is_empty()).then_some(ReuseNotice {
            share,
            threshold: self.profile.reuse_threshold,
        }))
    }

    /// Whether `project`'s look reads as a photograph, for its drawn
    /// scenes: a catalog style that is photographic, a learned look, or a
    /// look from the channel's notes, which Bardo cannot tell.
    pub(crate) fn photographic_look(&self, project: &VideoProject) -> Result<bool, RepositoryError> {
        if self.style_section(project, StyleSection::Visual)?.is_some() {
            return Ok(true);
        }
        Ok(match self.video_style(project)? {
            StyleChoice::FromNotes => true,
            StyleChoice::Catalog(style) => style.is_photographic(),
        })
    }

    /// Why `timeline` turns the synthetic-content disclosure on in
    /// `project`, a video whose dossier uses *Real facts*; empty for any
    /// other.
    pub(crate) fn synthetic_reasons_of(
        &self,
        project: &VideoProject,
        timeline: &Timeline,
        plan: Option<&ScenePlan>,
    ) -> Result<Vec<SyntheticReason>, RepositoryError> {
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

    /// Whether the Dossier stage suggests a style that does not read as a
    /// photograph for reconstructions: *Real facts* is ticked and the look
    /// is photographic. The user decides.
    pub fn suggests_drawn_look(&self, video: VideoProjectId) -> Result<bool, RepositoryError> {
        let Some(project) = self.themes.project(video)? else {
            return Ok(false);
        };
        let real_facts = self
            .dossiers
            .dossier(video)?
            .is_some_and(|dossier| dossier.marks().uses(Mark::Fact));
        Ok(real_facts && !project.is_ad() && self.photographic_look(&project)?)
    }
}
