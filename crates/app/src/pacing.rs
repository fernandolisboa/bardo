//! The pacing check (#475): the stretches of a cut where the picture does
//! not change for longer than the video's limit, listed with their times
//! in the editor and in the render review. Measured on this computer from
//! the cut, with no model and no cost, and it never blocks.
//!
//! The limit is the video format's (Settings › Dossier), or the median
//! shot measured in the references of the learned style in use, while its
//! *Pacing* is not switched off.

use std::time::Duration;

use bardo_domain::{
    Gate, Narration, RepositoryError, ScenePlan, StillLimit, StillLimits, StillStretch,
    StyleSection, Timeline, UserProfile, VideoFormat, VideoMeasures, VideoProject, entrances,
    style_still_limit,
};

use crate::composed_scenes::scene_words;
use crate::i18n::Text;
use crate::{AppError, Bardo};

/// The stretches of a cut over its limit, as the editor and the render
/// review list them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PacingNotice {
    pub limit: Duration,
    pub basis: PacingBasis,
    /// In the cut's order; never empty.
    pub stretches: Vec<StillStretch>,
}

/// Where a video's limit comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PacingBasis {
    /// Its format's setting.
    Format(VideoFormat),
    /// The median shot of the learned style in use, by its name.
    Style(String),
}

impl PacingNotice {
    pub fn longest(&self) -> Duration {
        self.stretches
            .iter()
            .map(|stretch| stretch.length)
            .max()
            .unwrap_or_default()
    }

    /// The render review's warning.
    pub fn gate(&self) -> Gate {
        Gate::StillStretches {
            count: self.stretches.len(),
            longest: self.longest(),
            limit: self.limit,
        }
    }
}

impl Bardo {
    /// How long one picture may stay unchanged in each format before the
    /// check lists it (5 s in a Short and 10 s in a long video unless
    /// changed in Settings › Dossier).
    pub fn still_limits(&self) -> StillLimits {
        self.profile.still_limits
    }

    /// Sets the limit of `format`, to the nearest one the form offers.
    pub fn set_still_limit(&mut self, format: VideoFormat, seconds: i64) -> Result<(), AppError> {
        let limits = self.profile.still_limits;
        let updated = UserProfile {
            still_limits: limits.with(format, StillLimit::new(seconds)),
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        Ok(())
    }

    /// What the check says of `timeline`, `project`'s cut of `plan` over
    /// `narration`; `None` while nothing stands still for too long.
    pub(crate) fn pacing_of(
        &self,
        project: &VideoProject,
        timeline: &Timeline,
        plan: Option<&ScenePlan>,
        narration: Option<&Narration>,
    ) -> Result<Option<PacingNotice>, RepositoryError> {
        let (limit, basis) = self.still_limit_of(project)?;
        let stretches = timeline.still_stretches(limit, |index| {
            let scene = plan?.scenes().get(index)?;
            let composition = scene
                .is_composed_scene()
                .then(|| scene.composition()?.composition())
                .flatten()?;
            let words = scene_words(narration, scene);
            Some(entrances(&composition.elements(), &words, scene.duration()))
        });
        Ok((!stretches.is_empty()).then_some(PacingNotice {
            limit,
            basis,
            stretches,
        }))
    }

    /// The limit `project` is held to, and where it comes from.
    fn still_limit_of(
        &self,
        project: &VideoProject,
    ) -> Result<(Duration, PacingBasis), RepositoryError> {
        if let Some((used, style)) = self.style_in_use(project)? {
            // A style with nothing written on pacing has no switch to turn
            // off, and its numbers still say how it is cut.
            let switched_off = !style.text.section(StyleSection::Pacing).trim().is_empty()
                && !used.switches.is_on(StyleSection::Pacing);
            if !switched_off {
                let measures: Vec<VideoMeasures> = self
                    .reference_videos
                    .reference_videos(style.id)?
                    .into_iter()
                    .filter_map(|video| video.measures)
                    .collect();
                if let Some(limit) = style_still_limit(&measures) {
                    return Ok((limit, PacingBasis::Style(style.name().to_owned())));
                }
            }
        }
        let format = self.video_format(project)?;
        let limit = self.still_limits().of(format).duration();
        Ok((limit, PacingBasis::Format(format)))
    }

    /// Where the limit comes from, as one sentence.
    pub fn pacing_basis_text(&self, notice: &PacingNotice) -> String {
        let limit = self.seconds(notice.limit);
        match &notice.basis {
            PacingBasis::Format(VideoFormat::Short) => {
                self.text_with(Text::PacingBasisShort, &[("limit", &limit)])
            }
            PacingBasis::Format(VideoFormat::Long) => {
                self.text_with(Text::PacingBasisLong, &[("limit", &limit)])
            }
            PacingBasis::Style(style) => self.text_with(
                Text::PacingBasisStyle,
                &[("limit", &limit), ("style", style)],
            ),
        }
    }

    /// A stretch as its row says it: where it starts and how long it lasts.
    pub fn still_stretch_text(&self, stretch: &StillStretch) -> String {
        self.text_with(
            Text::PacingStretch,
            &[
                ("at", &self.clock(stretch.at.as_secs())),
                ("length", &self.seconds(stretch.length)),
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use bardo_domain::{
        AnalysisLimit, LearnedStyle, LearnedStyleDraft, LearnedStyleId, ReferenceInput,
        ReferenceVideo, ReferenceVideoDraft, ReferenceVideoRepository as _, StyleInUse,
        StyleSwitches, VideoStyle,
    };

    use super::*;
    use crate::EditAction;
    use crate::scenes::tests::Harness;

    /// A long video's cut whose pictures all stand still, with its scenes'
    /// starts and lengths.
    fn still_cut(h: &Harness) -> (Bardo, VideoProject, Vec<StillStretch>) {
        *h.speech.length.lock().unwrap() = Duration::from_secs(20);
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let mut editor = app.open_editor(project.id).unwrap();
        app.edit(&mut editor, EditAction::MotionEverywhere(None))
            .unwrap();
        let view = app.editor_view(project.id).unwrap();
        let scenes = (view.clips.iter())
            .map(|clip| StillStretch {
                at: clip.at,
                length: clip.duration,
            })
            .collect();
        (app, project, scenes)
    }

    fn notice(app: &Bardo, project: &VideoProject) -> Option<PacingNotice> {
        app.editor_view(project.id).unwrap().pacing
    }

    /// A style whose references were measured, their shots `median` long.
    fn style(app: &Bardo, h: &Harness, pacing: &str, median: &[u64]) -> LearnedStyle {
        let mut draft = LearnedStyleDraft {
            name: "Paper atlas".into(),
            ..LearnedStyleDraft::default()
        };
        *draft.section_mut(StyleSection::Script) = "Opens on a question.".into();
        *draft.section_mut(StyleSection::Pacing) = pacing.into();
        let style = app.create_learned_style(None, draft).unwrap();
        for shot in median {
            let mut video = reference(style.id);
            video.measures = Some(VideoMeasures {
                measured: Duration::from_secs(60),
                shots: 12,
                average_shot: Duration::from_secs(5),
                median_shot: Duration::from_millis(*shot),
                loudness_tenths: None,
            });
            h.db.save_reference_video(&video).unwrap();
        }
        style
    }

    fn reference(style: LearnedStyleId) -> ReferenceVideo {
        ReferenceVideo::from_file(
            style,
            &ReferenceVideoDraft {
                input: ReferenceInput::File("/videos/reference.mp4".into()),
                label: "A reference".into(),
                start: Duration::ZERO,
                confirmed: true,
                board: false,
            },
            Duration::from_secs(300),
            AnalysisLimit::DEFAULT,
            SystemTime::UNIX_EPOCH,
        )
        .unwrap()
    }

    fn use_style(app: &Bardo, project: &VideoProject, style: &LearnedStyle, on: &[StyleSection]) {
        app.set_style_for_video(
            project.id,
            VideoStyle::Own(StyleInUse {
                style: style.id,
                switches: StyleSwitches::of(on),
            }),
        )
        .unwrap();
    }

    #[test]
    fn the_editor_and_the_render_review_list_what_stands_still_for_too_long() {
        let h = Harness::new();
        let (mut app, project, scenes) = still_cut(&h);
        app.set_still_limit(VideoFormat::Long, 2).unwrap();
        let limit = Duration::from_secs(2);
        let long: Vec<_> = scenes.into_iter().filter(|s| s.length > limit).collect();
        assert!(!long.is_empty());
        let found = notice(&app, &project).unwrap();
        assert_eq!(found.stretches, long);
        assert_eq!(found.limit, limit);
        assert_eq!(found.basis, PacingBasis::Format(VideoFormat::Long));

        let review = app.render_review(project.id).unwrap();
        assert_eq!(review.pacing.as_ref(), Some(&found));
        let gate = found.gate();
        assert!(review.gates.contains(&gate));
        assert!(!gate.blocks(), "a warning, never a lock");
        let text = app.gate_text(&gate);
        assert!(text.contains("2.0 s"), "{text}");
        assert!(text.contains(&app.seconds(found.longest())), "{text}");
    }

    #[test]
    fn a_picture_that_moves_and_a_higher_limit_leave_nothing_to_list() {
        let h = Harness::new();
        let (mut app, project, scenes) = still_cut(&h);
        app.set_still_limit(VideoFormat::Long, 2).unwrap();
        // The other format's limit is not this video's.
        app.set_still_limit(VideoFormat::Short, 30).unwrap();
        assert!(notice(&app, &project).is_some());
        let longest = scenes.iter().map(|s| s.length).max().unwrap();
        app.set_still_limit(VideoFormat::Long, longest.as_secs() as i64 + 1)
            .unwrap();
        assert_eq!(notice(&app, &project), None);
        app.set_still_limit(VideoFormat::Long, 2).unwrap();
        let mut editor = app.open_editor(project.id).unwrap();
        app.edit(
            &mut editor,
            EditAction::VaryMotion(bardo_domain::MotionStrength::Subtle),
        )
        .unwrap();
        assert_eq!(notice(&app, &project), None);
        assert_eq!(app.render_review(project.id).unwrap().pacing, None);
    }

    #[test]
    fn a_learned_style_in_use_gives_its_measured_median_shot() {
        let h = Harness::new();
        let (mut app, project, _) = still_cut(&h);
        app.set_still_limit(VideoFormat::Long, 30).unwrap();
        assert_eq!(notice(&app, &project), None);

        let measured = style(&app, &h, "Scenes of two seconds.", &[2_100, 2_300]);
        use_style(&app, &project, &measured, &[StyleSection::Pacing]);
        let found = notice(&app, &project).unwrap();
        assert_eq!(found.limit, Duration::from_millis(2_200));
        assert_eq!(found.basis, PacingBasis::Style("Paper atlas".into()));
        assert!(app.pacing_basis_text(&found).contains("Paper atlas"));

        // Its Pacing switched off: the format's limit again.
        use_style(&app, &project, &measured, &[StyleSection::Script]);
        assert_eq!(notice(&app, &project), None);
    }

    #[test]
    fn a_style_with_no_words_on_pacing_still_gives_its_measures() {
        let h = Harness::new();
        let (mut app, project, _) = still_cut(&h);
        app.set_still_limit(VideoFormat::Long, 30).unwrap();
        let measured = style(&app, &h, "", &[2_100]);
        use_style(&app, &project, &measured, &[StyleSection::Script]);
        assert!(notice(&app, &project).is_some());
    }

    #[test]
    fn a_style_never_measured_leaves_the_formats_limit() {
        let h = Harness::new();
        let (mut app, project, _) = still_cut(&h);
        app.set_still_limit(VideoFormat::Long, 2).unwrap();
        let unmeasured = style(&app, &h, "Fast.", &[]);
        h.db.save_reference_video(&reference(unmeasured.id))
            .unwrap();
        use_style(&app, &project, &unmeasured, &[StyleSection::Pacing]);
        let found = notice(&app, &project).unwrap();
        assert_eq!(found.basis, PacingBasis::Format(VideoFormat::Long));
    }
}
