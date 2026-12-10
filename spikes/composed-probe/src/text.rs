//! Text for the frame ways (1 and 3): shaped by a Rust port of HarfBuzz,
//! so kerning, ligatures and composed accents come out as HarfBuzz would
//! set them, and measured in pixels. Two shapers can be built in:
//! harfrust (the maintained port, on read-fonts) or rustybuzz (its older
//! sibling, on ttf-parser, which the app already ships through usvg).
//! Shaping a string is cached: a frame redraws the same labels, and a
//! counting number only has a few dozen strings.

// Outlines are read only by way 1.
#![cfg_attr(not(feature = "skia"), allow(dead_code))]

use std::collections::HashMap;

#[cfg(all(feature = "harfrust", not(feature = "rustybuzz")))]
use harfrust::{Buffer, Font, ShapeOptions, ShaperFont};
#[cfg(feature = "rustybuzz")]
use rustybuzz::UnicodeBuffer as Buffer;
#[cfg(feature = "rustybuzz")]
type Font = rustybuzz::Face<'static>;

use crate::scene::{Anchor, FontId, Measure};

/// A glyph placed in font units, x from the run's start, y up.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub id: u32,
    pub x: f32,
    pub y: f32,
}

pub struct Run {
    pub glyphs: Vec<Placed>,
    /// In font units.
    pub advance: f32,
}

/// Where a glyph outline goes, in font units, y up.
pub trait Outline {
    fn move_to(&mut self, x: f32, y: f32);
    fn line_to(&mut self, x: f32, y: f32);
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32);
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32);
    fn close(&mut self);
}

struct Sink<'a>(&'a mut dyn Outline);

#[cfg(all(feature = "harfrust", not(feature = "rustybuzz")))]
impl harfrust::font::glyph::outline::PathSink for Sink<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.0.quad_to(cx, cy, x, y);
    }
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.0.curve_to(cx0, cy0, cx1, cy1, x, y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

#[cfg(feature = "rustybuzz")]
impl rustybuzz::ttf_parser::OutlineBuilder for Sink<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.0.quad_to(cx, cy, x, y);
    }
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.0.curve_to(cx0, cy0, cx1, cy1, x, y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

pub struct Fonts {
    faces: Vec<(FontId, Font)>,
    cache: HashMap<(FontId, String), std::rc::Rc<Run>>,
    buffer: Option<Buffer>,
}

impl Fonts {
    pub fn new() -> anyhow::Result<Self> {
        let faces = FontId::ALL
            .iter()
            .map(|&id| {
                #[cfg(all(feature = "harfrust", not(feature = "rustybuzz")))]
                let font = Font::new(id.bytes(), 0);
                #[cfg(feature = "rustybuzz")]
                let font = Font::from_slice(id.bytes(), 0);
                font.map(|font| (id, font))
                    .ok_or_else(|| anyhow::anyhow!("{id:?} is not a font"))
            })
            .collect::<anyhow::Result<_>>()?;
        Ok(Self {
            faces,
            cache: HashMap::new(),
            buffer: Some(Buffer::new()),
        })
    }

    pub fn font(&self, id: FontId) -> &Font {
        &self
            .faces
            .iter()
            .find(|(f, _)| *f == id)
            .expect("every font is loaded")
            .1
    }

    pub fn units_per_em(&self, id: FontId) -> f32 {
        self.font(id).units_per_em() as f32
    }

    /// Sends glyph `glyph`'s outline to `out`; false when it has none.
    pub fn outline(&self, id: FontId, glyph: u32, out: &mut dyn Outline) -> bool {
        let mut sink = Sink(out);
        #[cfg(all(feature = "harfrust", not(feature = "rustybuzz")))]
        {
            use harfrust::font::glyph::outline::{DrawMemory, DrawOptions};
            self.font(id)
                .outline_glyphs()
                .get(harfrust::GlyphId::new(glyph))
                .is_some_and(|g| {
                    g.draw(&DrawOptions::new(), DrawMemory::Scratch, &mut sink)
                        .is_ok()
                })
        }
        #[cfg(feature = "rustybuzz")]
        {
            u16::try_from(glyph).is_ok_and(|g| {
                self.font(id)
                    .outline_glyph(rustybuzz::ttf_parser::GlyphId(g), &mut sink)
                    .is_some()
            })
        }
    }

    pub fn shape(&mut self, id: FontId, text: &str) -> std::rc::Rc<Run> {
        if let Some(run) = self.cache.get(&(id, text.to_string())) {
            return run.clone();
        }
        let run = self.shape_uncached(id, text);
        let run = std::rc::Rc::new(run);
        self.cache.insert((id, text.to_string()), run.clone());
        run
    }

    #[cfg(all(feature = "harfrust", not(feature = "rustybuzz")))]
    fn shape_uncached(&mut self, id: FontId, text: &str) -> Run {
        let mut buffer = self.buffer.take().unwrap_or_default();
        buffer.clear();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        let shaper = ShaperFont::new(self.font(id));
        let run = match harfrust::shape(&shaper, &mut buffer, ShapeOptions::new()) {
            Ok(()) => runs(
                buffer.glyph_infos().iter().map(|i| i.glyph_id),
                buffer
                    .glyph_positions()
                    .iter()
                    .map(|p| (p.x_advance, p.x_offset, p.y_offset)),
            ),
            Err(_) => Run {
                glyphs: Vec::new(),
                advance: 0.0,
            },
        };
        self.buffer = Some(buffer);
        run
    }

    #[cfg(feature = "rustybuzz")]
    fn shape_uncached(&mut self, id: FontId, text: &str) -> Run {
        let mut buffer = self.buffer.take().unwrap_or_default();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        let shaped = rustybuzz::shape(self.font(id), &[], buffer);
        let run = runs(
            shaped.glyph_infos().iter().map(|i| i.glyph_id),
            shaped
                .glyph_positions()
                .iter()
                .map(|p| (p.x_advance, p.x_offset, p.y_offset)),
        );
        self.buffer = Some(shaped.clear());
        run
    }

    /// Where a run starts so that `anchor` sits at `x`.
    pub fn start(&mut self, id: FontId, size: f32, text: &str, x: f32, anchor: Anchor) -> f32 {
        let width = self.width(id, size, text);
        match anchor {
            Anchor::Left => x,
            Anchor::Center => x - width / 2.0,
            Anchor::Right => x - width,
        }
    }
}

fn runs(ids: impl Iterator<Item = u32>, positions: impl Iterator<Item = (i32, i32, i32)>) -> Run {
    let mut x = 0.0;
    let glyphs = ids
        .zip(positions)
        .map(|(id, (advance, dx, dy))| {
            let placed = Placed {
                id,
                x: x + dx as f32,
                y: dy as f32,
            };
            x += advance as f32;
            placed
        })
        .collect();
    Run { glyphs, advance: x }
}

impl Measure for Fonts {
    fn width(&mut self, font: FontId, size: f32, text: &str) -> f32 {
        let scale = size / self.units_per_em(font);
        self.shape(font, text).advance * scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accented_letters_shape_to_one_glyph_each_and_kern() {
        let mut fonts = Fonts::new().unwrap();
        // Precomposed and decomposed "ã" both come out as glyphs with ink.
        let composed = fonts.shape(FontId::Poppins, "ação");
        assert_eq!(composed.glyphs.len(), 4);
        assert!(
            composed.glyphs.iter().all(|g| g.id != 0),
            "no missing glyph"
        );
        let decomposed = fonts.shape(FontId::Poppins, "a\u{0303}");
        assert!(decomposed.glyphs.iter().all(|g| g.id != 0));
        for text in ["Até onde", "Júpiter", "Ênfase", "“naïve”", "São João"] {
            for id in FontId::ALL {
                assert!(
                    fonts.shape(id, text).glyphs.iter().all(|g| g.id != 0),
                    "{id:?} {text}"
                );
            }
        }
        // "AV" is narrower than "A" and "V" set apart when the font kerns.
        let pair = fonts.width(FontId::Poppins, 100.0, "AV");
        let apart =
            fonts.width(FontId::Poppins, 100.0, "A") + fonts.width(FontId::Poppins, 100.0, "V");
        assert!(pair < apart, "{pair} {apart}");
    }
}
