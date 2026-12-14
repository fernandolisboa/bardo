//! What is drawn in a learned look (#387, ADR-0052 decision 13): a
//! learned look is known by its render line's text alone, so saving a
//! changed line, deleting a style with Visual in use, or switching Visual
//! first shows how many videos have images in the look and how many World
//! reference pictures are kept for it. Those images then count as another
//! look, as when a video changes its catalog style: nothing is drawn
//! again by itself.
//!
//! The videos counted are the ones that use the style, its own or
//! followed from their channel, or one of its linked copies, in every
//! project, archived ones included: an independent copy or another style
//! with the same line keeps the old line, so its videos are not touched.
//! The World's pictures are keyed by the line's text alone, so every
//! picture kept for the look is counted.

use bardo_domain::{
    LearnedLook, LearnedStyleId, LibraryItem, Look, RepositoryError, VideoLook, VideoProject,
};

use crate::{Bardo, LearnedStyleError};

/// What is drawn in one learned look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LookUse {
    /// The videos with at least one image in the look: a scene's image,
    /// one waiting for review, a cast portrait or a drawn thumbnail
    /// background.
    pub videos: usize,
    /// The World reference pictures kept for the look.
    pub pictures: usize,
}

impl LookUse {
    /// Nothing is drawn in the look: a change of it needs no warning.
    pub fn is_empty(&self) -> bool {
        self.videos == 0 && self.pictures == 0
    }
}

impl Bardo {
    /// What is drawn in the learned look of the style's render line as it
    /// is saved; nothing for a style without a line.
    pub fn learned_look_use(&self, style: LearnedStyleId) -> Result<LookUse, LearnedStyleError> {
        let style = self.own_learned_style(style)?;
        Ok(match LearnedLook::new(style.text.render_line()) {
            Some(look) => self.look_use(style.id, &look)?,
            None => LookUse::default(),
        })
    }

    /// What is drawn in `look`, the line of `style`: in the videos that
    /// use the style or a linked copy of it, and in the World.
    pub(crate) fn look_use(
        &self,
        style: LearnedStyleId,
        look: &LearnedLook,
    ) -> Result<LookUse, RepositoryError> {
        let mut styles = vec![style];
        styles.extend(
            self.world_book
                .sharing
                .linked_copies(LibraryItem::Style(style))?
                .into_iter()
                .filter_map(|copy| match copy {
                    LibraryItem::Style(copy) => Some(copy),
                    _ => None,
                }),
        );
        let drawn = VideoLook::Learned(look.clone());
        let mut videos = 0;
        for video in self.every_video()? {
            // Ads take no learned style.
            if video.is_ad() {
                continue;
            }
            let default = match video.channel {
                Some(channel) => self.styles.channel_style(channel)?,
                None => None,
            };
            let uses = self
                .styles
                .video_style(video.id)?
                .in_use(default)
                .is_some_and(|used| styles.contains(&used.style));
            if uses && self.drawn_in(&video, &drawn)? {
                videos += 1;
            }
        }
        let world = Look::Learned(look.clone());
        let mut owners: Vec<Option<bardo_domain::ProjectId>> = vec![None];
        owners.extend(
            self.projects
                .projects(self.profile.id)?
                .into_iter()
                .map(|project| Some(project.id)),
        );
        let mut pictures = 0;
        for owner in owners {
            for item in self.world_book.world.characters(self.profile.id, owner)? {
                pictures += self
                    .world_book
                    .world
                    .pictures(item.id)?
                    .iter()
                    .filter(|picture| picture.kept && picture.look == world)
                    .count();
            }
        }
        Ok(LookUse { videos, pictures })
    }

    /// Every video of the profile: each channel's, then the loose ones.
    fn every_video(&self) -> Result<Vec<VideoProject>, RepositoryError> {
        let mut videos = Vec::new();
        for channel in self.channels.list(self.profile.id)? {
            videos.extend(self.themes.projects(channel.id)?);
        }
        videos.extend(self.themes.loose_projects(self.profile.id)?);
        Ok(videos)
    }

    /// Whether `video` has an image drawn in `look`.
    fn drawn_in(&self, video: &VideoProject, look: &VideoLook) -> Result<bool, RepositoryError> {
        if let Some(plan) = self.scene_plans.scene_plan(video.id)? {
            let scenes = plan
                .scenes()
                .iter()
                .flat_map(|scene| scene.image().into_iter().chain(scene.pending()));
            let portraits = plan.cast().iter().filter_map(|cast| cast.portrait());
            if scenes
                .chain(portraits)
                .any(|image| look.drew(&image.generation.prompt))
            {
                return Ok(true);
            }
        }
        Ok(self
            .thumbnails
            .drawn_backgrounds(video.id)?
            .iter()
            .any(|background| look.drew(&background.prompt)))
    }
}

#[cfg(test)]
mod tests {
    use bardo_domain::{
        ImageShape, JobState, LearnedStyle, LearnedStyleDraft, LibraryItem, StyleField, StyleInUse,
        StyleSection, StyleSwitches, VideoStyle,
    };

    use super::*;
    use crate::scenes::tests::{Harness, cast_answer, cast_project, done, wait_done};
    use crate::{BudgetConsent, Text};

    const GOUACHE: &str = "Soft gouache shapes on warm paper, low contrast, a muted palette.";
    const INK: &str = "Loose ink washes on rough paper, high contrast, two colors.";
    const FRAMING: &str = "Close on hands, then a wide shot from a low camera.";
    const STYLE_WORDS: &str = "Render this whole image in this visual style";

    fn style(app: &Bardo, line: &str) -> LearnedStyle {
        let mut draft = LearnedStyleDraft {
            name: "Gouache".into(),
            render_line: line.into(),
            ..LearnedStyleDraft::default()
        };
        *draft.section_mut(StyleSection::Visual) = FRAMING.into();
        *draft.section_mut(StyleSection::Pacing) = "Scenes of four seconds.".into();
        let project = app.open_project().unwrap().map(|project| project.id);
        app.create_learned_style(project, draft).unwrap()
    }

    fn visual(style: &LearnedStyle) -> VideoStyle {
        VideoStyle::Own(StyleInUse {
            style: style.id,
            switches: StyleSwitches::of(&[StyleSection::Visual]),
        })
    }

    fn look(line: &str) -> VideoLook {
        VideoLook::Learned(LearnedLook::new(line).unwrap())
    }

    fn with_line(app: &Bardo, style: &LearnedStyle, line: &str) -> LearnedStyleDraft {
        let mut draft = LearnedStyleDraft::from(&app.own_learned_style(style.id).unwrap().text);
        draft.render_line = line.into();
        draft
    }

    #[test]
    fn with_visual_on_every_image_carries_the_render_line_and_off_nothing_changes() {
        let h = Harness::new();
        let app = h.start();
        let project = cast_project(&h, &app);
        let gouache = style(&app, GOUACHE);
        app.set_style_for_video(project.id, visual(&gouache))
            .unwrap();

        // The planner is told a style was chosen, in the words Bardo adds,
        // and gets the framing notes; Pacing is off and adds nothing.
        h.answer(cast_answer());
        done(
            &app,
            app.plan_scenes(project.id, false, BudgetConsent::Ask)
                .unwrap(),
        );
        let asked = h.text.requests().pop().unwrap();
        assert!(asked.prompt.contains(&format!(
            "Visual style: chosen. Bardo adds it to every image itself, in these words: {GOUACHE}"
        )));
        assert!(
            asked
                .prompt
                .ends_with(&format!(":\n<style_framing>\n{FRAMING}\n</style_framing>"))
        );
        assert!(!asked.prompt.contains("<style_pacing>"));

        done(
            &app,
            app.generate_scene_images(project.id, BudgetConsent::Ask)
                .unwrap(),
        );
        let requests = h.images.requests.lock().unwrap().clone();
        assert_eq!(requests.len(), 4, "the chef, then three scenes");
        let line = look(GOUACHE).line().unwrap();
        assert_eq!(requests[0].shape, ImageShape::Portrait);
        assert!(
            requests[0]
                .prompt
                .ends_with("with the whole face clearly lit.")
        );
        for request in &requests {
            assert_eq!(request.prompt.matches(STYLE_WORDS).count(), 1);
            assert!(request.prompt.contains(&line), "{}", request.prompt);
        }
        let view = app.scenes(project.id).unwrap();
        assert_eq!(view.style, look(GOUACHE));
        assert_eq!(view.learned_style.as_deref(), Some("Gouache"));
        assert!(view.restyled.is_empty());
        let summary = app.video_summary(project.id).unwrap();
        assert_eq!(summary.learned_style.as_deref(), Some("Gouache"));
        assert_eq!(summary.style, bardo_domain::StyleChoice::FromNotes);

        // Visual off: the stored choice (the notes) applies again, and
        // every image is in another look.
        app.set_style_for_video(
            project.id,
            VideoStyle::Own(StyleInUse {
                style: gouache.id,
                switches: StyleSwitches::of(&[StyleSection::Pacing]),
            }),
        )
        .unwrap();
        let view = app.scenes(project.id).unwrap();
        assert_eq!(view.style, *VideoLook::from_notes());
        assert_eq!(view.learned_style, None);
        assert_eq!(view.restyled, [0, 1, 2]);
        done(
            &app,
            app.redraw_restyled_scenes(project.id, BudgetConsent::Ask)
                .unwrap(),
        );
        let requests = h.images.requests.lock().unwrap().clone();
        assert_eq!(requests.len(), 8, "the chef again, then the scenes");
        assert!(
            requests[4..]
                .iter()
                .all(|r| !r.prompt.contains(STYLE_WORDS))
        );
    }

    #[test]
    fn an_edited_render_line_is_another_look_and_bardo_says_so_first() {
        let h = Harness::new();
        let app = h.start();
        let project = cast_project(&h, &app);
        let gouache = style(&app, GOUACHE);
        assert_eq!(
            app.learned_look_use(gouache.id).unwrap(),
            LookUse::default()
        );
        // Nothing is drawn in it yet: a new line needs no warning.
        app.edit_learned_style(gouache.id, with_line(&app, &gouache, INK), false)
            .unwrap();
        app.edit_learned_style(gouache.id, with_line(&app, &gouache, GOUACHE), false)
            .unwrap();
        app.set_style_for_video(project.id, visual(&gouache))
            .unwrap();
        h.images.decline("control room");
        let failed = app
            .generate_scene_images(project.id, BudgetConsent::Ask)
            .unwrap();
        assert_eq!(wait_done(&app, failed).state(), JobState::Failed);
        h.images.accept_all();
        let used = app.learned_look_use(gouache.id).unwrap();
        assert_eq!(
            used,
            LookUse {
                videos: 1,
                pictures: 0
            }
        );

        // Another line is refused until the user saw how many.
        let refused = app
            .edit_learned_style(gouache.id, with_line(&app, &gouache, INK), false)
            .unwrap_err();
        assert!(matches!(refused, LearnedStyleError::LookInUse(seen) if seen == used));
        assert_eq!(refused.message(), Text::LearnedLookChanges);
        assert_eq!(
            app.own_learned_style(gouache.id)
                .unwrap()
                .text
                .render_line(),
            GOUACHE,
            "nothing saved"
        );
        // Whitespace alone is the same line and the same look.
        let mut spaced = with_line(&app, &gouache, &format!("  {GOUACHE}  "));
        *spaced.section_mut(StyleSection::Music) = "Slow piano.".into();
        app.edit_learned_style(gouache.id, spaced, false).unwrap();
        app.edit_learned_style(gouache.id, with_line(&app, &gouache, INK), true)
            .unwrap();

        // What was drawn stays, in another look; the chef's portrait is
        // drawn again first.
        let view = app.scenes(project.id).unwrap();
        assert_eq!(view.style, look(INK));
        assert_eq!(view.restyled, [0, 1], "the declined scene has no image");
        assert_eq!(
            view.restyle_estimate,
            Some(
                app.estimate(&[crate::scenes::images_call(
                    &crate::pictures::default_picture(),
                    3
                )])
                .unwrap()
            )
        );
        // A job of the earlier line is not run again.
        let refused = app.retry_job(failed).unwrap_err();
        assert!(matches!(refused, crate::jobs::JobActionError::Restyled));
        // Back on its line, it runs.
        app.edit_learned_style(gouache.id, with_line(&app, &gouache, GOUACHE), true)
            .unwrap();
        app.retry_job(failed).unwrap();
        done(&app, failed);
        let request = h.images.requests.lock().unwrap().last().cloned().unwrap();
        assert!(look(GOUACHE).drew(&request.prompt));
    }

    #[test]
    fn making_a_style_global_or_opening_it_from_a_file_changes_no_images_look() {
        let h = Harness::new();
        let app = h.start();
        let project = cast_project(&h, &app);
        let gouache = style(&app, GOUACHE);
        app.set_style_for_video(project.id, visual(&gouache))
            .unwrap();
        done(
            &app,
            app.generate_scene_images(project.id, BudgetConsent::Ask)
                .unwrap(),
        );
        let file = app.item_file(LibraryItem::Style(gouache.id)).unwrap();

        // Global, it is the same text: the same look.
        app.make_item_global(LibraryItem::Style(gouache.id), None, true)
            .unwrap();
        let view = app.scenes(project.id).unwrap();
        assert_eq!(view.style, look(GOUACHE));
        assert!(view.restyled.is_empty());

        // Opened from its file, its text arrives as pending; accepted, the
        // line is the same look, and saying so needs no warning.
        let opened = app.open_item_text(&file, None, false).unwrap();
        let LibraryItem::Style(opened) = opened else {
            panic!("a style");
        };
        let accepted = app
            .accept_pending_text(opened, StyleField::RenderLine, GOUACHE, false)
            .unwrap();
        assert_eq!(accepted.text.render_line(), GOUACHE);
        // No video uses the copy yet: changing its line touches none.
        assert_eq!(app.learned_look_use(opened).unwrap().videos, 0);
        assert_eq!(app.learned_look_use(gouache.id).unwrap().videos, 1);
        app.set_style_for_video(project.id, visual(&accepted))
            .unwrap();
        assert_eq!(app.learned_look_use(opened).unwrap().videos, 1);
        assert_eq!(
            app.learned_look_use(gouache.id).unwrap().videos,
            0,
            "the video left it"
        );
        let view = app.scenes(project.id).unwrap();
        assert!(view.restyled.is_empty(), "the copy draws in the same look");

        // Accepting another line asks first, as an edit does.
        app.styles
            .set_pending_text(
                opened,
                &bardo_domain::PendingText {
                    field: StyleField::RenderLine,
                    text: INK.into(),
                    written_at: std::time::SystemTime::now(),
                },
            )
            .unwrap();
        let refused = app
            .accept_pending_text(opened, StyleField::RenderLine, INK, false)
            .unwrap_err();
        assert!(matches!(
            refused,
            LearnedStyleError::LookInUse(LookUse { videos: 1, .. })
        ));
        assert_eq!(
            app.own_learned_style(opened).unwrap().text.render_line(),
            GOUACHE
        );
        app.accept_pending_text(opened, StyleField::RenderLine, INK, true)
            .unwrap();
        assert_eq!(app.scenes(project.id).unwrap().restyled, [0, 1, 2]);
    }
    /// Another style with the same line is a style of its own: changing
    /// its line touches no video that uses the first, so Bardo saves it
    /// without asking.
    #[test]
    fn a_style_no_video_uses_changes_its_line_without_asking() {
        let h = Harness::new();
        let app = h.start();
        let project = cast_project(&h, &app);
        let gouache = style(&app, GOUACHE);
        app.set_style_for_video(project.id, visual(&gouache))
            .unwrap();
        done(
            &app,
            app.generate_scene_images(project.id, BudgetConsent::Ask)
                .unwrap(),
        );
        let mut draft = with_line(&app, &gouache, GOUACHE);
        draft.name = "Gouache, again".into();
        let twin = app
            .create_learned_style(app.open_project().unwrap().map(|open| open.id), draft)
            .unwrap();
        assert_eq!(app.learned_look_use(twin.id).unwrap().videos, 0);
        app.edit_learned_style(twin.id, with_line(&app, &twin, INK), false)
            .unwrap();
        assert!(app.scenes(project.id).unwrap().restyled.is_empty());
        assert!(matches!(
            app.edit_learned_style(gouache.id, with_line(&app, &gouache, INK), false),
            Err(LearnedStyleError::LookInUse(LookUse { videos: 1, .. }))
        ));
    }
}
