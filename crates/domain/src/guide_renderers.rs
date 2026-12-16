//! Which motion guide renderers the user offers, and which one draws by
//! default (#624, docs/spec/motion-guides.md, ADR-0062): Settings ›
//! Motion guides. Both renderers start on, with Rust as the default.
//! With both off, guides are not offered anywhere.

use crate::GuideRendererId;

/// Which renderer draws a guide unless the user picks another for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GuideDefault {
    /// This renderer draws every guide.
    Renderer(GuideRendererId),
    /// The user picks one for each guide. Offered only with both on.
    Ask,
}

impl GuideDefault {
    pub const ALL: [Self; 3] = [
        Self::Renderer(GuideRendererId::Rust),
        Self::Renderer(GuideRendererId::Cpp),
        Self::Ask,
    ];

    /// The stable name stored and written to a settings file.
    pub fn code(self) -> &'static str {
        match self {
            Self::Renderer(renderer) => renderer.code(),
            Self::Ask => "ask",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|default| default.code() == code)
    }
}

/// What a place that draws a guide offers, by the user's settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuidePick {
    /// Both renderers are off: no guide is offered.
    Hidden,
    /// This renderer draws the guide.
    Use(GuideRendererId),
    /// The user picks a renderer for this guide, among those on.
    Ask,
}

/// The user's motion guide renderers: each one on or off, and the
/// default. Kept consistent: a default that names a renderer names one
/// that is on, and *Ask each time* stands only with both on (unless both
/// are off, when the default is kept for the day one comes back on).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuideRendererSettings {
    rust: bool,
    cpp: bool,
    default: GuideDefault,
}

impl Default for GuideRendererSettings {
    /// A new install: both on, Rust by default.
    fn default() -> Self {
        Self {
            rust: true,
            cpp: true,
            default: GuideDefault::Renderer(GuideRendererId::Rust),
        }
    }
}

impl GuideRendererSettings {
    /// Settings as stored, made consistent: a default that no longer
    /// fits goes to a renderer that is on.
    pub fn new(rust: bool, cpp: bool, default: GuideDefault) -> Self {
        Self { rust, cpp, default }.consistent()
    }

    pub fn is_on(self, renderer: GuideRendererId) -> bool {
        match renderer {
            GuideRendererId::Rust => self.rust,
            GuideRendererId::Cpp => self.cpp,
        }
    }

    /// The renderers on, Rust first.
    pub fn on(self) -> Vec<GuideRendererId> {
        GuideRendererId::ALL
            .into_iter()
            .filter(|renderer| self.is_on(*renderer))
            .collect()
    }

    pub fn default_renderer(self) -> GuideDefault {
        self.default
    }

    /// The defaults the form offers: each renderer that is on, and *Ask
    /// each time* with both on.
    pub fn defaults_offered(self) -> Vec<GuideDefault> {
        let mut offered: Vec<_> = self.on().into_iter().map(GuideDefault::Renderer).collect();
        if offered.len() == GuideRendererId::ALL.len() {
            offered.push(GuideDefault::Ask);
        }
        offered
    }

    /// `renderer` turned on or off. Turning off the default's renderer
    /// moves the default to the one still on, which the form shows at
    /// once; *Ask each time* with one left on becomes that one.
    pub fn turned(self, renderer: GuideRendererId, on: bool) -> Self {
        let mut next = self;
        match renderer {
            GuideRendererId::Rust => next.rust = on,
            GuideRendererId::Cpp => next.cpp = on,
        }
        next.consistent()
    }

    /// `default` set, or `None` when the form does not offer it: a
    /// renderer that is off, or *Ask each time* without both on.
    pub fn with_default(self, default: GuideDefault) -> Option<Self> {
        self.defaults_offered()
            .contains(&default)
            .then_some(Self { default, ..self })
    }

    /// What a place that draws a guide offers.
    pub fn pick(self) -> GuidePick {
        if self.on().is_empty() {
            return GuidePick::Hidden;
        }
        match self.default {
            GuideDefault::Renderer(renderer) => GuidePick::Use(renderer),
            GuideDefault::Ask => GuidePick::Ask,
        }
    }

    fn consistent(self) -> Self {
        let on = self.on();
        let Some(first) = on.first().copied() else {
            // Both off: nothing is offered; the default waits.
            return self;
        };
        let fits = match self.default {
            GuideDefault::Renderer(renderer) => self.is_on(renderer),
            GuideDefault::Ask => on.len() == GuideRendererId::ALL.len(),
        };
        if fits {
            self
        } else {
            Self {
                default: GuideDefault::Renderer(first),
                ..self
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use GuideRendererId::{Cpp, Rust};

    #[test]
    fn a_new_install_has_both_on_and_rust_by_default() {
        let settings = GuideRendererSettings::default();
        assert!(settings.is_on(Rust));
        assert!(settings.is_on(Cpp));
        assert_eq!(settings.default_renderer(), GuideDefault::Renderer(Rust));
        assert_eq!(settings.pick(), GuidePick::Use(Rust));
    }

    #[test]
    fn ask_each_time_is_offered_only_with_both_on() {
        let both = GuideRendererSettings::default();
        assert_eq!(
            both.defaults_offered(),
            [
                GuideDefault::Renderer(Rust),
                GuideDefault::Renderer(Cpp),
                GuideDefault::Ask
            ]
        );
        let asking = both.with_default(GuideDefault::Ask).unwrap();
        assert_eq!(asking.pick(), GuidePick::Ask);

        let rust_only = both.turned(Cpp, false);
        assert_eq!(rust_only.defaults_offered(), [GuideDefault::Renderer(Rust)]);
        assert_eq!(rust_only.with_default(GuideDefault::Ask), None);
        assert_eq!(rust_only.with_default(GuideDefault::Renderer(Cpp)), None);
    }

    #[test]
    fn turning_off_the_default_moves_it_to_the_one_still_on() {
        let cpp = GuideRendererSettings::default()
            .with_default(GuideDefault::Renderer(Cpp))
            .unwrap();
        let moved = cpp.turned(Cpp, false);
        assert_eq!(moved.default_renderer(), GuideDefault::Renderer(Rust));
        assert_eq!(moved.pick(), GuidePick::Use(Rust));

        let asking = GuideRendererSettings::default()
            .with_default(GuideDefault::Ask)
            .unwrap();
        let rust_off = asking.turned(Rust, false);
        assert_eq!(rust_off.default_renderer(), GuideDefault::Renderer(Cpp));
    }

    #[test]
    fn both_off_hides_guides_and_keeps_the_default_for_later() {
        let asking = GuideRendererSettings::default()
            .with_default(GuideDefault::Ask)
            .unwrap();
        let off = asking.turned(Rust, false).turned(Cpp, false);
        assert_eq!(off.pick(), GuidePick::Hidden);
        assert!(off.defaults_offered().is_empty());
        assert_eq!(off.with_default(GuideDefault::Renderer(Rust)), None);
        // One back on: the default it had left is the one on.
        let back = off.turned(Cpp, true);
        assert_eq!(back.pick(), GuidePick::Use(Cpp));
    }

    #[test]
    fn stored_settings_that_do_not_fit_are_made_consistent() {
        let stored = GuideRendererSettings::new(true, false, GuideDefault::Ask);
        assert_eq!(stored.default_renderer(), GuideDefault::Renderer(Rust));
        let stored = GuideRendererSettings::new(false, true, GuideDefault::Renderer(Rust));
        assert_eq!(stored.default_renderer(), GuideDefault::Renderer(Cpp));
        let stored = GuideRendererSettings::new(false, false, GuideDefault::Ask);
        assert_eq!(stored.default_renderer(), GuideDefault::Ask);
        assert_eq!(stored.pick(), GuidePick::Hidden);
    }

    #[test]
    fn defaults_read_back_from_their_codes() {
        for default in GuideDefault::ALL {
            assert_eq!(GuideDefault::from_code(default.code()), Some(default));
        }
        assert_eq!(GuideDefault::from_code("three-js"), None);
    }
}
