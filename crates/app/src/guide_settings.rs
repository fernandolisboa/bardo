//! Settings › Motion guides (#624, docs/spec/motion-guides.md, ADR-0062):
//! each guide renderer on or off and the default one. Both off hides
//! guides everywhere; a renderer that is on but not on this computer reads
//! as unavailable, and none stands in for it.

use bardo_domain::{GuideDefault, GuidePick, GuideRendererId, GuideRendererSettings};

use crate::{AppError, Bardo};

impl Bardo {
    /// The user's motion guide renderers: which are on, and the default.
    pub fn guide_renderer_settings(&self) -> GuideRendererSettings {
        self.profile.guide_renderers
    }

    /// Whether `renderer` is on this computer. Bardo's own Rust port
    /// always is; the C++ engine is when its program shipped with Bardo.
    pub fn guide_renderer_available(&self, renderer: GuideRendererId) -> bool {
        self.guide_renderers.has(renderer)
    }

    /// What a place that draws a guide offers: nothing with both
    /// renderers off, the default renderer, or the user's pick each time.
    pub fn guide_pick(&self) -> GuidePick {
        self.profile.guide_renderers.pick()
    }

    /// Turns `renderer` on or off. Turning off the default's renderer
    /// moves the default to the one still on.
    pub fn set_guide_renderer_on(
        &mut self,
        renderer: GuideRendererId,
        on: bool,
    ) -> Result<(), AppError> {
        let next = self.profile.guide_renderers.turned(renderer, on);
        self.save_guide_renderers(next)
    }

    /// Sets the default renderer. `Ok(false)`, and nothing saved, when
    /// the form does not offer it: a renderer that is off, or *Ask each
    /// time* without both on.
    pub fn set_guide_default(&mut self, default: GuideDefault) -> Result<bool, AppError> {
        let Some(next) = self.profile.guide_renderers.with_default(default) else {
            return Ok(false);
        };
        self.save_guide_renderers(next)?;
        Ok(true)
    }

    /// Sets every motion guide setting at once (a settings file's), made
    /// consistent; nothing is saved when they are the ones here.
    pub fn set_guide_renderers(&mut self, settings: GuideRendererSettings) -> Result<(), AppError> {
        let next = GuideRendererSettings::new(
            settings.is_on(GuideRendererId::Rust),
            settings.is_on(GuideRendererId::Cpp),
            settings.default_renderer(),
        );
        self.save_guide_renderers(next)
    }

    fn save_guide_renderers(&mut self, next: GuideRendererSettings) -> Result<(), AppError> {
        if next == self.profile.guide_renderers {
            return Ok(());
        }
        let updated = bardo_domain::UserProfile {
            guide_renderers: next,
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use bardo_domain::{GuideDefault, GuidePick, GuideRendererId};

    use crate::narrations::tests::Harness;

    #[test]
    fn a_new_install_offers_rust_by_default_with_both_on() {
        let harness = Harness::new();
        let app = harness.start();
        let settings = app.guide_renderer_settings();
        assert!(settings.is_on(GuideRendererId::Rust));
        assert!(settings.is_on(GuideRendererId::Cpp));
        assert_eq!(app.guide_pick(), GuidePick::Use(GuideRendererId::Rust));
    }

    #[test]
    fn the_rust_port_is_always_here() {
        let harness = Harness::new();
        let app = harness.start();
        assert!(app.guide_renderer_available(GuideRendererId::Rust));
    }

    #[test]
    fn the_choice_is_kept_across_starts() {
        let harness = Harness::new();
        let mut app = harness.start();
        assert!(app.set_guide_default(GuideDefault::Ask).unwrap());
        assert_eq!(app.guide_pick(), GuidePick::Ask);
        drop(app);
        let mut app = harness.start();
        assert_eq!(app.guide_pick(), GuidePick::Ask);

        app.set_guide_renderer_on(GuideRendererId::Rust, false)
            .unwrap();
        assert_eq!(app.guide_pick(), GuidePick::Use(GuideRendererId::Cpp));
        drop(app);
        let app = harness.start();
        assert!(!app.guide_renderer_settings().is_on(GuideRendererId::Rust));
        assert_eq!(app.guide_pick(), GuidePick::Use(GuideRendererId::Cpp));
    }

    #[test]
    fn both_off_hides_guides_everywhere() {
        let harness = Harness::new();
        let mut app = harness.start();
        app.set_guide_renderer_on(GuideRendererId::Rust, false)
            .unwrap();
        app.set_guide_renderer_on(GuideRendererId::Cpp, false)
            .unwrap();
        assert_eq!(app.guide_pick(), GuidePick::Hidden);
    }

    #[test]
    fn a_guide_is_not_queued_with_a_renderer_that_is_off() {
        let harness = Harness::new();
        let mut app = harness.start();
        let project = crate::narrations::tests::project(&app).id;
        app.set_guide_renderer_on(GuideRendererId::Cpp, false)
            .unwrap();
        let starter = include_str!("../../domain/src/motion_guide/scenes/starter.json");
        let refused = app.draw_motion_guide(
            project,
            starter,
            bardo_domain::FrameShape::Landscape,
            GuideRendererId::Cpp,
        );
        assert!(matches!(
            refused,
            Err(crate::GuideOrderError::Off(GuideRendererId::Cpp))
        ));
        assert!(
            app.draw_motion_guide(
                project,
                starter,
                bardo_domain::FrameShape::Landscape,
                GuideRendererId::Rust,
            )
            .is_ok()
        );
    }

    #[test]
    fn a_default_the_form_does_not_offer_is_not_saved() {
        let harness = Harness::new();
        let mut app = harness.start();
        app.set_guide_renderer_on(GuideRendererId::Cpp, false)
            .unwrap();
        assert!(!app.set_guide_default(GuideDefault::Ask).unwrap());
        assert!(
            !app.set_guide_default(GuideDefault::Renderer(GuideRendererId::Cpp))
                .unwrap()
        );
        assert_eq!(app.guide_pick(), GuidePick::Use(GuideRendererId::Rust));
    }
}
