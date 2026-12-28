//! Every text on screen takes a role of the type scale (issue #866). A
//! text that names none inherits the window's size, which no style sets:
//! larger than the title over it in one style, smaller in another. The
//! size ratchet reads the sources and cannot see a size that is missing,
//! so this test draws every place with the showcase's data and looks at
//! the size each text was laid out at.
//!
//! As it draws every place, it also counts how many times a frame measures
//! what lies deepest in each ([`kit::gauge`], issue #944).
//!
//! A state the data do not reach is not looked at; there the window's own
//! size stands in, which is the body's ([`kit::text_ground`]).

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use bardo_app::bardo_domain::UiStyle;
use bardo_app::{ShowcasePlace, TextRole};
use gpui_kit::{
    Bounds, DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, LineLayout, NoopTextSystem,
    Pixels, PlatformTextSystem, RenderGlyphParams, Size, TestAppContext, TestDispatcher,
    TextRenderingMode, size,
};

use crate::shell::Shell;
use crate::{appearance, kit, layout};

/// The test platform's text system, which also keeps the texts laid out,
/// each with its size.
pub(crate) struct Watch {
    system: NoopTextSystem,
    texts: Mutex<Vec<(String, Pixels)>>,
}

impl Default for Watch {
    fn default() -> Self {
        Self {
            system: NoopTextSystem::new(),
            texts: Mutex::default(),
        }
    }
}

impl Watch {
    /// The texts laid out since the last call, but blank ones.
    pub(crate) fn take(&self) -> Vec<(String, Pixels)> {
        std::mem::take(&mut self.texts.lock().unwrap())
    }

    /// Of [`Self::take`], those at the size a text with no role inherits.
    fn take_roleless(&self) -> impl Iterator<Item = String> {
        self.take()
            .into_iter()
            .filter(|(_, size)| *size == kit::fixed(bardo_app::REM))
            .map(|(text, _)| text)
    }
}

impl PlatformTextSystem for Watch {
    fn layout_line(&self, text: &str, size: Pixels, runs: &[FontRun]) -> LineLayout {
        if !text.trim().is_empty() {
            self.texts.lock().unwrap().push((text.to_owned(), size));
        }
        self.system.layout_line(text, size, runs)
    }

    fn add_fonts(&self, fonts: Vec<Cow<'static, [u8]>>) -> anyhow::Result<()> {
        self.system.add_fonts(fonts)
    }

    fn all_font_names(&self) -> Vec<String> {
        self.system.all_font_names()
    }

    fn font_id(&self, font: &Font) -> anyhow::Result<FontId> {
        self.system.font_id(font)
    }

    fn font_metrics(&self, font: FontId) -> FontMetrics {
        self.system.font_metrics(font)
    }

    fn typographic_bounds(&self, font: FontId, glyph: GlyphId) -> anyhow::Result<Bounds<f32>> {
        self.system.typographic_bounds(font, glyph)
    }

    fn advance(&self, font: FontId, glyph: GlyphId) -> anyhow::Result<Size<f32>> {
        self.system.advance(font, glyph)
    }

    fn glyph_for_char(&self, font: FontId, char: char) -> Option<GlyphId> {
        self.system.glyph_for_char(font, char)
    }

    fn glyph_raster_bounds(
        &self,
        params: &RenderGlyphParams,
    ) -> anyhow::Result<Bounds<DevicePixels>> {
        self.system.glyph_raster_bounds(params)
    }

    fn rasterize_glyph(
        &self,
        params: &RenderGlyphParams,
        bounds: Bounds<DevicePixels>,
    ) -> anyhow::Result<(Size<DevicePixels>, Vec<u8>)> {
        self.system.rasterize_glyph(params, bounds)
    }

    fn recommended_rendering_mode(&self, font: FontId, size: Pixels) -> TextRenderingMode {
        self.system.recommended_rendering_mode(font, size)
    }
}

/// The sizes each place is drawn in: the window Bardo opens with and the
/// smallest, where lists, inspectors and the navigation take another form.
const WINDOWS: [(f32, f32); 2] = [
    appearance::OPENING_WINDOW,
    (crate::MIN_WIDTH, crate::MIN_HEIGHT),
];

// A test each, so they run side by side: each draws every place twice.

#[test]
fn every_text_takes_a_role_in_bancada() {
    every_text_takes_a_role(UiStyle::Bancada);
}

#[test]
fn every_text_takes_a_role_in_palco() {
    every_text_takes_a_role(UiStyle::Palco);
}

#[test]
fn every_text_takes_a_role_in_caderno() {
    every_text_takes_a_role(UiStyle::Caderno);
}

/// A new style gets its test above.
#[test]
fn every_style_is_drawn() {
    assert_eq!(
        UiStyle::ALL,
        &[UiStyle::Bancada, UiStyle::Palco, UiStyle::Caderno]
    );
}

fn every_text_takes_a_role(style: UiStyle) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = crate::headless::showcase(folder.path());
    let watch = Arc::new(Watch::default());
    let mut cx =
        TestAppContext::build_with_text_system(TestDispatcher::new(0), None, watch.clone());
    cx.update(|cx| {
        gpui_kit::init(cx);
        appearance::init(style, appearance::Choices::of(&bardo), cx);
        crate::editor::init(cx);
        crate::guide_screen::init(cx);
        crate::appearance_panel::init(cx);
        crate::command_palette::init(cx);
        crate::kit::init_stops(cx);
        layout::follow(&bardo, cx);
        for role in TextRole::ALL {
            assert_ne!(
                appearance::look(cx).tokens.text(role),
                gpui_kit::rems(1.),
                "{style:?} draws {role:?} at the size of a text with no role: tell the two \
                 apart another way"
            );
        }
    });
    let (shell, cx) = cx.add_window_view(|window, cx| Shell::new(bardo, window, cx));
    shell.update(cx, |shell, cx| shell.prepare_showcase(cx));

    let mut windows = WINDOWS;
    let mut found: BTreeMap<String, String> = BTreeMap::new();
    let mut slow: Vec<String> = Vec::new();
    kit::gauge::take_most();
    for place in ShowcasePlace::all() {
        shell.update_in(cx, |shell, window, cx| shell.show_place(place, window, cx));
        // The last place was drawn at the last size: this one starts there,
        // so each size is drawn once.
        windows.reverse();
        for (width, height) in windows {
            let window = size(kit::fixed(width), kit::fixed(height));
            if cx.update(|shown, _| shown.viewport_size()) != window {
                cx.simulate_resize(window);
            }
            cx.run_until_parked();
            let measured = kit::gauge::take_most();
            if measured > kit::gauge::AT_MOST {
                slow.push(format!("{place:?}, {width} px wide: {measured} times"));
            }
            for text in watch.take_roleless() {
                found
                    .entry(text)
                    .or_insert_with(|| format!("{place:?}, {width} px wide"));
            }
        }
    }
    assert!(
        found.is_empty(),
        "in {style:?}, give these {} texts a role (`text_body()`, `text_heading()`…): {found:#?}",
        found.len()
    );
    assert!(
        slow.is_empty(),
        "in {style:?} a frame measures one leaf more than {} times: {}: {slow:#?}",
        kit::gauge::AT_MOST,
        kit::gauge::ADVICE
    );
}
