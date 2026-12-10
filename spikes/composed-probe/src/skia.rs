//! Way 1: every frame drawn with tiny-skia (the app's renderer for product
//! shots and end cards), text as glyph outlines (read by read-fonts or ttf-parser)
//! filled as paths, anti-aliased like any other shape.

use std::collections::HashMap;

use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, Path, PathBuilder, Pixmap, Point, Rect,
    Shader, SpreadMode, Transform,
};

use crate::raster::Raster;
use crate::scene::{FontId, Op, Rgba};
use crate::text::{Fonts, Outline};

pub struct Skia {
    pixmap: Pixmap,
    fonts: Fonts,
    /// Glyph outlines in font units, y up.
    outlines: HashMap<(FontId, u32), Option<Path>>,
}

impl Skia {
    pub fn new(width: u32, height: u32) -> anyhow::Result<Self> {
        Ok(Self {
            pixmap: Pixmap::new(width, height).ok_or_else(|| anyhow::anyhow!("no pixmap"))?,
            fonts: Fonts::new()?,
            outlines: HashMap::new(),
        })
    }

    fn outline(&mut self, font: FontId, id: u32) -> Option<Path> {
        if let Some(path) = self.outlines.get(&(font, id)) {
            return path.clone();
        }
        let mut sink = Sink(PathBuilder::new());
        let path = if self.fonts.outline(font, id, &mut sink) {
            sink.0.finish()
        } else {
            None
        };
        self.outlines.insert((font, id), path.clone());
        path
    }
}

struct Sink(PathBuilder);

impl Outline for Sink {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }
    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.0.quad_to(cx0, cy0, x, y);
    }
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.0.cubic_to(cx0, cy0, cx1, cy1, x, y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

fn paint(color: Rgba) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(color.0, color.1, color.2, color.3);
    paint.anti_alias = true;
    paint
}

fn color(c: Rgba) -> Color {
    Color::from_rgba8(c.0, c.1, c.2, c.3)
}

fn round_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    // A circle's quarter as a cubic.
    let k = r * 0.552_284_8;
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(x + w - r, y);
    p.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    p.line_to(x + w, y + h - r);
    p.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    p.line_to(x + r, y + h);
    p.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    p.close();
    p.finish()
}

impl Raster for Skia {
    fn measure(&mut self) -> &mut dyn crate::scene::Measure {
        &mut self.fonts
    }

    fn draw(&mut self, ops: &[Op]) -> &[u8] {
        let (w, h) = (self.pixmap.width() as f32, self.pixmap.height() as f32);
        for op in ops {
            match op {
                Op::Ground { top, bottom } => {
                    let shader = LinearGradient::new(
                        Point::from_xy(0.0, 0.0),
                        Point::from_xy(0.0, h),
                        vec![
                            GradientStop::new(0.0, color(*top)),
                            GradientStop::new(1.0, color(*bottom)),
                        ],
                        SpreadMode::Pad,
                        Transform::identity(),
                    )
                    .unwrap_or(Shader::SolidColor(color(*top)));
                    let p = Paint {
                        shader,
                        ..Paint::default()
                    };
                    if let Some(rect) = Rect::from_xywh(0.0, 0.0, w, h) {
                        self.pixmap.fill_rect(rect, &p, Transform::identity(), None);
                    }
                }
                Op::RoundRect {
                    x,
                    y,
                    w,
                    h,
                    r,
                    color,
                } => {
                    if let Some(path) = round_rect(*x, *y, *w, *h, *r) {
                        self.pixmap.fill_path(
                            &path,
                            &paint(*color),
                            FillRule::Winding,
                            Transform::identity(),
                            None,
                        );
                    }
                }
                Op::Circle { cx, cy, r, color } => {
                    if let Some(path) = PathBuilder::from_circle(*cx, *cy, *r) {
                        self.pixmap.fill_path(
                            &path,
                            &paint(*color),
                            FillRule::Winding,
                            Transform::identity(),
                            None,
                        );
                    }
                }
                Op::Text {
                    font,
                    size,
                    x,
                    y,
                    anchor,
                    text,
                    color,
                } => {
                    let start = self.fonts.start(*font, *size, text, *x, *anchor);
                    let scale = size / self.fonts.units_per_em(*font);
                    let run = self.fonts.shape(*font, text);
                    let p = paint(*color);
                    for g in &run.glyphs {
                        if let Some(path) = self.outline(*font, g.id) {
                            // Font units, y up, to pixels, y down.
                            let t = Transform::from_row(
                                scale,
                                0.0,
                                0.0,
                                -scale,
                                start + g.x * scale,
                                y - g.y * scale,
                            );
                            self.pixmap.fill_path(&path, &p, FillRule::Winding, t, None);
                        }
                    }
                }
            }
        }
        self.pixmap.data()
    }
}
