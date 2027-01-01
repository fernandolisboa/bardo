//! Settings › Motion guides (#624, docs/spec/motion-guides.md): each
//! renderer on or off, whether it is on this computer, and the default.

use bardo_app::bardo_domain::{GuideDefault, GuideRendererId};
use bardo_app::{Control, Text, TourAnchor};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context};

use super::SettingsScreen;
use crate::guide;
use crate::kit::{self, Tone};
use crate::parts::{FieldHint, FormField, FormGroup};
use crate::shell::tr;

impl SettingsScreen {
    /// Settings › Motion guides: the renderers, then the default one, or
    /// the notice that guides are offered nowhere with both off.
    pub(super) fn render_motion_guides(&self, cx: &mut Context<Self>) -> AnyElement {
        let renderers = self.guide_renderers_group(cx);
        let default = self.guide_default_group(cx);
        self.tab_form_split(vec![renderers, default], 1, cx)
    }

    fn guide_renderers_group(&self, cx: &mut Context<Self>) -> FormGroup {
        let fields: Vec<FormField> = GuideRendererId::ALL
            .into_iter()
            .map(|renderer| self.guide_renderer_field(renderer, cx))
            .collect();
        let bardo = self.bardo.read(cx);
        FormGroup::new(tr(bardo, Text::GuideRenderersTitle))
            .more(guide::more(bardo, guide::refs::GUIDE_RENDERERS))
            .note(FieldHint::always(tr(bardo, Text::GuideRenderersNote)))
            .fields(fields)
    }

    /// A renderer as a field: its name with whether it is on (or not on
    /// this computer), its switch, and what it draws.
    fn guide_renderer_field(&self, renderer: GuideRendererId, cx: &mut Context<Self>) -> FormField {
        let bardo = self.bardo.read(cx);
        let settings = bardo.guide_renderer_settings();
        let on = settings.is_on(renderer);
        let here = bardo.guide_renderer_available(renderer);
        let (name, about) = match renderer {
            GuideRendererId::Rust => (Text::GuideRendererRust, Text::GuideRendererRustHint),
            GuideRendererId::Cpp => (Text::GuideRendererCpp, Text::GuideRendererCppHint),
        };
        let state = match (here, on) {
            (false, _) => kit::chip(Tone::Warning, tr(bardo, Text::GuideRendererMissing), cx),
            (true, true) => kit::chip(Tone::Success, tr(bardo, Text::GuideRendererOn), cx),
            (true, false) => kit::chip(Tone::Neutral, tr(bardo, Text::GuideRendererOff), cx),
        };
        let switch = kit::checkbox(
            ("guide-renderer-on", renderer as usize),
            tr(bardo, Text::GuideRendererOffer),
            on,
        )
        .on_click(cx.listener(move |this, checked: &bool, _, cx| {
            let on = *checked;
            let saved = this.bardo.update(cx, |bardo, cx| {
                let saved = bardo.set_guide_renderer_on(renderer, on);
                cx.notify();
                saved
            });
            this.guides_error = saved
                .err()
                .map(|_| (renderer, Text::GuideRenderersNotSaved));
            if this.guides_error.is_none() {
                this.guide_default_error = None;
            }
            cx.notify();
        }));
        // A renderer that is on but not here: why no guide is drawn with
        // it, and that none stands in for it.
        let missing = (on && !here)
            .then(|| kit::notice(Tone::Warning, tr(bardo, Text::GuideRendererMissingNote), cx));
        let control = kit::about(v_flex(), bardo.text(name).into_owned(), tr(bardo, name))
            .min_w_0()
            .gap_2()
            .child(switch)
            .children(missing);
        let anchor = match renderer {
            GuideRendererId::Rust => TourAnchor::Control(Control::SettingsGuideRust),
            GuideRendererId::Cpp => TourAnchor::Control(Control::SettingsGuideCpp),
        };
        FormField::new(tr(bardo, name), control)
            .anchor(anchor)
            .info(state)
            .refused(
                self.guides_error
                    .filter(|(failed, _)| *failed == renderer)
                    .map(|(_, error)| error),
                bardo,
            )
            .hint(FieldHint::always(tr(bardo, about)))
    }

    fn guide_default_group(&self, cx: &mut Context<Self>) -> FormGroup {
        let bardo = self.bardo.read(cx);
        let settings = bardo.guide_renderer_settings();
        let offered = settings.defaults_offered();
        let group = FormGroup::unnamed().anchor(TourAnchor::Control(Control::SettingsGuideDefault));
        if offered.is_empty() {
            // Both off: nothing to pick from, and guides are offered
            // nowhere.
            return group.body(kit::notice(
                Tone::Neutral,
                tr(bardo, Text::GuideRenderersBothOff),
                cx,
            ));
        }
        let name = |default: GuideDefault| match default {
            GuideDefault::Renderer(GuideRendererId::Rust) => "Rust".into(),
            GuideDefault::Renderer(GuideRendererId::Cpp) => "C++".into(),
            GuideDefault::Ask => tr(bardo, Text::GuideDefaultAsk),
        };
        // Every choice is shown; one the settings do not offer (a renderer
        // off, or Ask each time without both on) is greyed.
        let segments = GuideDefault::ALL
            .into_iter()
            .map(|default| kit::Segment::from(name(default)).disabled(!offered.contains(&default)));
        let chosen = settings.default_renderer();
        // A default this copy of Bardo cannot draw with stays the user's
        // choice; the tab says so under it.
        let missing = match chosen {
            GuideDefault::Renderer(renderer) => !bardo.guide_renderer_available(renderer),
            GuideDefault::Ask => false,
        };
        let picker = kit::segmented(
            "guide-default",
            segments,
            GuideDefault::ALL
                .iter()
                .position(|default| *default == chosen),
            cx.listener(|this, picked: &usize, _, cx| {
                let Some(default) = GuideDefault::ALL.get(*picked).copied() else {
                    return;
                };
                let saved = this.bardo.update(cx, |bardo, cx| {
                    let saved = bardo.set_guide_default(default);
                    cx.notify();
                    saved
                });
                this.guide_default_error = saved.err().map(|_| Text::GuideRenderersNotSaved);
                if this.guide_default_error.is_none() {
                    this.guides_error = None;
                }
                cx.notify();
            }),
            cx,
        );
        group.field(
            FormField::new(
                tr(bardo, Text::GuideDefaultLabel),
                // The well holds its segments, not the row's width.
                h_flex().child(picker),
            )
            .refused(self.guide_default_error, bardo)
            .after(
                missing
                    .then(|| kit::notice(Tone::Warning, tr(bardo, Text::GuideDefaultMissing), cx)),
            )
            .hint(guide::hint(
                bardo,
                tr(bardo, Text::GuideDefaultHint),
                guide::refs::GUIDE_DEFAULT,
                true,
            ))
            .wide(),
        )
    }
}
