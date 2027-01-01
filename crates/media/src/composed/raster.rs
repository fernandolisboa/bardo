//! Fills a display list on a tiny-skia pixmap: shapes anti-aliased, text
//! as the fonts' glyph outlines (cached per glyph) filled as paths, and
//! everything but the ground and a character's pictures cut to the
//! composed room.

use std::collections::HashMap;
use std::sync::Arc;

use harfrust::font::glyph::outline::{DrawMemory, DrawOptions, PathSink};
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LinearGradient, Mask, Paint, Path, PathBuilder, Pixmap,
    PixmapPaint, Point, Rect, Shader, SpreadMode, Stroke, Transform,
};

use bardo_domain::{RgbFrame, TypePair};

use super::design::Layout;
use super::display::{Anchor, Area, Op, Rgba};
use super::figure::BadPicture;
use super::text::{BadFont, Face, Shaper};

/// Draws frames of one size, one at a time.
pub struct Renderer {
    pixmap: Pixmap,
    room: Mask,
    shaper: Shaper,
    /// What [`Op::Picture`] names.
    pictures: Arc<Vec<Pixmap>>,
    /// Glyph outlines in font units, y up; `None` for a glyph with none
    /// (a space).
    outlines: HashMap<(Face, u32), Option<Arc<Path>>>,
}

/// A frame that cannot be drawn.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RenderError {
    #[error("a frame of this size cannot be drawn")]
    Size,
    #[error(transparent)]
    Font(#[from] BadFont),
    #[error("a drawing thread stopped unexpectedly")]
    Worker,
    #[error("a text has a letter its font cannot draw")]
    MissingGlyph,
    #[error(transparent)]
    Picture(#[from] BadPicture),
}

impl Renderer {
    /// A renderer for frames `size` large, drawing in `room` with the
    /// fonts of `pair`.
    pub fn new(size: (u32, u32), room: Area, pair: TypePair) -> Result<Renderer, RenderError> {
        let pixmap = Pixmap::new(size.0, size.1).ok_or(RenderError::Size)?;
        let mut mask = Mask::new(size.0, size.1).ok_or(RenderError::Size)?;
        let path = Rect::from_xywh(room.x, room.y, room.width, room.height)
            .map(PathBuilder::from_rect)
            .ok_or(RenderError::Size)?;
        mask.fill_path(&path, FillRule::Winding, false, Transform::identity());
        Ok(Renderer {
            pixmap,
            room: mask,
            shaper: Shaper::new(pair)?,
            pictures: Arc::default(),
            outlines: HashMap::new(),
        })
    }

    /// A renderer for the frames of `layout`.
    pub fn of(layout: &Layout) -> Result<Renderer, RenderError> {
        let renderer = Renderer::new(layout.size(), layout.room(), layout.type_pair())?;
        Ok(Renderer {
            pictures: layout.pictures(),
            ..renderer
        })
    }

    fn outline(&mut self, face: Face, glyph: u32) -> Option<Arc<Path>> {
        if let Some(path) = self.outlines.get(&(face, glyph)) {
            return path.clone();
        }
        let mut sink = Sink(PathBuilder::new());
        let drawn = self
            .shaper
            .font(face)
            .outline_glyphs()
            .get(harfrust::GlyphId::new(glyph))
            .is_some_and(|outline| {
                outline
                    .draw(&DrawOptions::new(), DrawMemory::Scratch, &mut sink)
                    .is_ok()
            });
        let path = if drawn {
            sink.0.finish().map(Arc::new)
        } else {
            None
        };
        self.outlines.insert((face, glyph), path.clone());
        path
    }

    /// Draws `ops` and gives the frame: RGBA, four bytes a pixel, rows
    /// top to bottom. Every frame starts from a ground, so it is opaque.
    pub fn draw(&mut self, ops: &[Op]) -> &[u8] {
        self.pixmap.fill(Color::BLACK);
        self.put(ops);
        self.pixmap.data()
    }

    /// Draws `ops` over `under`, a frame of the renderer's own size, and
    /// gives the frame as [`Self::draw`] does.
    pub fn draw_over(&mut self, under: &RgbFrame, ops: &[Op]) -> Result<&[u8], RenderError> {
        let (width, height) = (self.pixmap.width(), self.pixmap.height());
        let whole = width as usize * height as usize * 3;
        if (under.width, under.height) != (width, height) || under.rgb.len() != whole {
            return Err(RenderError::Size);
        }
        let pixels = self.pixmap.data_mut();
        for (pixel, under) in pixels
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(under.rgb.as_chunks::<3>().0)
        {
            pixel[..3].copy_from_slice(under);
            pixel[3] = 255;
        }
        self.put(ops);
        match self.shaper.missing_glyph() {
            true => Err(RenderError::MissingGlyph),
            false => Ok(self.pixmap.data()),
        }
    }

    fn put(&mut self, ops: &[Op]) {
        let (width, height) = (self.pixmap.width() as f32, self.pixmap.height() as f32);
        for op in ops {
            match op {
                Op::Ground { top, bottom } => {
                    let shader = match top == bottom {
                        true => Shader::SolidColor(colour(*top)),
                        false => LinearGradient::new(
                            Point::from_xy(0.0, 0.0),
                            Point::from_xy(0.0, height),
                            vec![
                                GradientStop::new(0.0, colour(*top)),
                                GradientStop::new(1.0, colour(*bottom)),
                            ],
                            SpreadMode::Pad,
                            Transform::identity(),
                        )
                        .unwrap_or(Shader::SolidColor(colour(*top))),
                    };
                    let paint = Paint {
                        shader,
                        ..Paint::default()
                    };
                    if let Some(rect) = Rect::from_xywh(0.0, 0.0, width, height) {
                        self.pixmap
                            .fill_rect(rect, &paint, Transform::identity(), None);
                    }
                }
                Op::Rect {
                    area,
                    radius,
                    colour,
                } => {
                    if let Some(path) = round_rect(area, *radius) {
                        self.pixmap.fill_path(
                            &path,
                            &paint(*colour),
                            FillRule::Winding,
                            Transform::identity(),
                            Some(&self.room),
                        );
                    }
                }
                Op::Picture { picture, x, y } => {
                    if let Some(picture) = self.pictures.get(*picture) {
                        self.pixmap.draw_pixmap(
                            *x,
                            *y,
                            picture.as_ref(),
                            &PixmapPaint::default(),
                            Transform::identity(),
                            None,
                        );
                    }
                }
                Op::Circle {
                    x,
                    y,
                    radius,
                    colour,
                } => {
                    if let Some(path) = PathBuilder::from_circle(*x, *y, *radius) {
                        self.pixmap.fill_path(
                            &path,
                            &paint(*colour),
                            FillRule::Winding,
                            Transform::identity(),
                            Some(&self.room),
                        );
                    }
                }
                Op::Line {
                    from,
                    to,
                    width,
                    colour,
                } => {
                    let mut path = PathBuilder::new();
                    path.move_to(from.0, from.1);
                    path.line_to(to.0, to.1);
                    if let Some(path) = path.finish() {
                        let stroke = Stroke {
                            width: *width,
                            line_cap: LineCap::Round,
                            ..Stroke::default()
                        };
                        self.pixmap.stroke_path(
                            &path,
                            &paint(*colour),
                            &stroke,
                            Transform::identity(),
                            Some(&self.room),
                        );
                    }
                }
                Op::Text {
                    face,
                    size,
                    x,
                    y,
                    anchor,
                    text,
                    colour,
                } => {
                    let run = self.shaper.shape(*face, text);
                    let scale = size / self.shaper.units_per_em(*face);
                    let width = run.advance * scale;
                    let start = match anchor {
                        Anchor::Left => *x,
                        Anchor::Centre => x - width / 2.0,
                        Anchor::Right => x - width,
                    };
                    let paint = paint(*colour);
                    for glyph in &run.glyphs {
                        let Some(path) = self.outline(*face, glyph.id) else {
                            continue;
                        };
                        // Font units, y up, to pixels, y down.
                        let transform = Transform::from_row(
                            scale,
                            0.0,
                            0.0,
                            -scale,
                            start + glyph.x * scale,
                            y - glyph.y * scale,
                        );
                        self.pixmap.fill_path(
                            &path,
                            &paint,
                            FillRule::Winding,
                            transform,
                            Some(&self.room),
                        );
                    }
                }
            }
        }
    }
}

struct Sink(PathBuilder);

impl PathSink for Sink {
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
        self.0.cubic_to(cx0, cy0, cx1, cy1, x, y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

fn colour(rgba: Rgba) -> Color {
    Color::from_rgba8(rgba.0, rgba.1, rgba.2, rgba.3)
}

fn paint(rgba: Rgba) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(rgba.0, rgba.1, rgba.2, rgba.3);
    paint.anti_alias = true;
    paint
}

fn round_rect(area: &Area, radius: f32) -> Option<Path> {
    let Area {
        x,
        y,
        width: w,
        height: h,
    } = *area;
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let r = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    if r == 0.0 {
        return Rect::from_xywh(x, y, w, h).map(PathBuilder::from_rect);
    }
    // A quarter circle as a cubic.
    let k = r * 0.552_284_8;
    let mut path = PathBuilder::new();
    path.move_to(x + r, y);
    path.line_to(x + w - r, y);
    path.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    path.line_to(x + w, y + h - r);
    path.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    path.line_to(x + r, y + h);
    path.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    path.line_to(x, y + r);
    path.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    path.close();
    path.finish()
}
