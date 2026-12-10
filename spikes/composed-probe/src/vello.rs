//! Way 3: every frame drawn with vello_cpu, text through its own glyph
//! runs (outlines from skrifa, cached and rasterized by glifo) at the
//! positions harfrust shaped.

use vello_cpu::color::AlphaColor;
use vello_cpu::kurbo::{Affine, Circle, Point, Rect, RoundedRect, Shape};
use vello_cpu::peniko::{Blob, ColorStop, FontData, Gradient};
use vello_cpu::{Glyph, Pixmap, RenderContext, RenderSettings, Resources};

use crate::raster::Raster;
use crate::scene::{FontId, Op, Rgba};
use crate::text::Fonts;

pub struct Vello {
    ctx: RenderContext,
    resources: Resources,
    pixmap: Pixmap,
    fonts: Fonts,
    data: Vec<(FontId, FontData)>,
}

fn color(c: Rgba) -> AlphaColor<vello_cpu::color::Srgb> {
    AlphaColor::from_rgba8(c.0, c.1, c.2, c.3)
}

impl Vello {
    pub fn new(width: u32, height: u32, threads: u16) -> anyhow::Result<Self> {
        let settings = RenderSettings {
            num_threads: threads,
            ..RenderSettings::default()
        };
        let (w, h) = (u16::try_from(width)?, u16::try_from(height)?);
        let data = FontId::ALL
            .iter()
            .map(|&id| {
                let bytes: std::sync::Arc<dyn AsRef<[u8]> + Send + Sync> =
                    std::sync::Arc::new(id.bytes());
                (id, FontData::new(Blob::new(bytes), 0))
            })
            .collect();
        Ok(Self {
            ctx: RenderContext::new_with(w, h, settings),
            resources: Resources::new(),
            pixmap: Pixmap::new(w, h),
            fonts: Fonts::new()?,
            data,
        })
    }
}

impl Raster for Vello {
    fn measure(&mut self) -> &mut dyn crate::scene::Measure {
        &mut self.fonts
    }

    fn draw(&mut self, ops: &[Op]) -> &[u8] {
        self.ctx.reset();
        let (w, h) = (self.ctx.width() as f64, self.ctx.height() as f64);
        for op in ops {
            match op {
                Op::Ground { top, bottom } => {
                    let gradient = Gradient::new_linear(Point::new(0.0, 0.0), Point::new(0.0, h))
                        .with_stops(
                            [
                                ColorStop::from((0.0, color(*top))),
                                ColorStop::from((1.0, color(*bottom))),
                            ]
                            .as_slice(),
                        );
                    self.ctx.set_paint(gradient);
                    self.ctx.fill_rect(&Rect::new(0.0, 0.0, w, h));
                }
                Op::RoundRect {
                    x,
                    y,
                    w,
                    h,
                    r,
                    color: c,
                } => {
                    let (x, y, w, h) = (*x as f64, *y as f64, *w as f64, *h as f64);
                    let r = (*r as f64).min(w / 2.0).min(h / 2.0);
                    self.ctx.set_paint(color(*c));
                    self.ctx
                        .fill_path(&RoundedRect::new(x, y, x + w, y + h, r).to_path(0.1));
                }
                Op::Circle {
                    cx,
                    cy,
                    r,
                    color: c,
                } => {
                    self.ctx.set_paint(color(*c));
                    self.ctx
                        .fill_path(&Circle::new((*cx as f64, *cy as f64), *r as f64).to_path(0.1));
                }
                Op::Text {
                    font,
                    size,
                    x,
                    y,
                    anchor,
                    text,
                    color: c,
                } => {
                    let start = self.fonts.start(*font, *size, text, *x, *anchor);
                    let scale = size / self.fonts.units_per_em(*font);
                    let run = self.fonts.shape(*font, text);
                    let data = &self
                        .data
                        .iter()
                        .find(|(f, _)| f == font)
                        .expect("every font is loaded")
                        .1;
                    self.ctx.set_paint(color(*c));
                    self.ctx
                        .set_transform(Affine::translate((start as f64, *y as f64)));
                    let glyphs = run.glyphs.iter().map(|g| Glyph {
                        id: g.id,
                        x: g.x * scale,
                        y: -g.y * scale,
                    });
                    let _ = self
                        .ctx
                        .glyph_run(&mut self.resources, data)
                        .font_size(*size)
                        .hint(false)
                        .fill_glyphs(glyphs);
                    self.ctx.reset_transform();
                }
            }
        }
        self.ctx.flush();
        self.ctx.render(&mut self.pixmap, &mut self.resources);
        self.pixmap.data_as_u8_slice()
    }
}
