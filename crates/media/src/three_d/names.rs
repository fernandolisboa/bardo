//! The names of a 3D scene, written over the frames Blender drew. Each text
//! stands still, clear of the captions and of each network's buttons, and a
//! line from it follows its place. They are written by Bardo, not drawn by
//! Blender: another name or another word never draws the scene again.

use bardo_domain::{Corners, FrameShape, Graphics, NameTrack, THREE_D_FPS};

use crate::composed::{
    Anchor, Area, ComposeError, Face, FitRule, Op, RenderError, Renderer, Rgba, Shaper,
    composed_room,
};
use crate::ffmpeg::{FrameSink, FrameSource, Monitor};

/// How long a name takes to come.
const COMES: f32 = 0.35;

/// Sizes in pixels of a frame 1080 on its short side.
const NAME: FitRule = FitRule::new(40.0, 26.0, 1);
const METRES: FitRule = FitRule::new(92.0, 60.0, 1);
const PAD: (f32, f32) = (22.0, 12.0);
/// Between a name and its place.
const AWAY: f32 = 70.0;
/// Between two places tried for a name.
const STEP: f32 = 16.0;
/// Between two names.
const APART: f32 = 14.0;

/// A text and where it stands.
#[derive(Debug, Clone, PartialEq)]
struct Label {
    text: String,
    face: Face,
    size: f32,
    area: Area,
    /// The baseline, from the area's top.
    baseline: f32,
    enters: f32,
    points: Option<Vec<(f64, f64, f64)>>,
}

/// Every name of a clip, laid out for frames of one size.
#[derive(Debug, Clone)]
pub struct Names {
    size: (u32, u32),
    unit: f32,
    labels: Vec<Label>,
    graphics: Graphics,
}

/// A text of a frame: how much of it is there, and the place it points at.
type Shown<'a> = (&'a Label, f32, Option<(f32, f32)>);

/// How much of `a` `b` covers, in square pixels.
fn shared(a: &Area, b: &Area) -> f32 {
    let across = a.right().min(b.right()) - a.x.max(b.x);
    let down = a.bottom().min(b.bottom()) - a.y.max(b.y);
    across.max(0.0) * down.max(0.0)
}

fn wider(area: &Area, by: f32) -> Area {
    Area {
        x: area.x - by,
        y: area.y - by,
        width: area.width + by * 2.0,
        height: area.height + by * 2.0,
    }
}

impl Names {
    /// Lays out `tracks` over frames of `size`, a frame of `shape`.
    pub fn of(
        tracks: &[NameTrack],
        shape: FrameShape,
        size: (u32, u32),
        graphics: &Graphics,
    ) -> Result<Self, RenderError> {
        let mut shaper = Shaper::new(graphics.type_pair)?;
        let share = size.0 as f32 / shape.size().0 as f32;
        let unit = size.0.min(size.1) as f32 / 1_080.0;
        let room = composed_room(shape);
        let room = Area {
            x: room.x * share,
            y: room.y * share,
            width: room.width * share,
            height: room.height * share,
        };
        let mut labels: Vec<Label> = Vec::new();
        // What points at nothing has one place only, so it goes first.
        let (loose, pointing): (Vec<_>, Vec<_>) =
            tracks.iter().partition(|track| track.points.is_none());
        for track in loose {
            let (width, height, text) = measure(&mut shaper, track, unit, room.width, true);
            let top = labels
                .last()
                .map_or(room.y, |last| last.area.bottom() + APART * unit);
            labels.push(text.at(Area {
                x: room.x,
                y: top,
                width,
                height,
            }));
        }
        let paths: Vec<Vec<(f32, f32, f32)>> =
            pointing.iter().map(|track| path(track, size)).collect();
        for (index, track) in pointing.iter().enumerate() {
            let (width, height, text) = measure(&mut shaper, track, unit, room.width, false);
            let around = track.around.map(|[left, top, right, bottom]| Area {
                x: left as f32 * size.0 as f32,
                y: top as f32 * size.1 as f32,
                width: (right - left) as f32 * size.0 as f32,
                height: (bottom - top) as f32 * size.1 as f32,
            });
            let cost = |area: &Area| {
                let near = wider(area, APART * unit);
                let over: f32 = labels.iter().map(|label| shared(&near, &label.area)).sum();
                let hidden = around.map_or(0.0, |around| shared(area, &around));
                let mut cost = (over * 20.0 + hidden) / (unit * unit);
                for (other, path) in paths.iter().enumerate() {
                    let weight = if other == index { 60_000.0 } else { 8_000.0 };
                    cost += weight * covered(&near, path);
                }
                cost + strays(area, &paths[index], unit)
            };
            let free = (
                (room.right() - width).max(room.x),
                (room.bottom() - height).max(room.y),
            );
            let steps = |from: f32, to: f32| {
                let count = ((to - from) / (STEP * unit)).ceil().max(1.0) as usize;
                (0..=count).map(move |step| from + (to - from) * step as f32 / count as f32)
            };
            let best = steps(room.y, free.1)
                .flat_map(|y| steps(room.x, free.0).map(move |x| (x, y)))
                .map(|(x, y)| {
                    let area = Area {
                        x,
                        y,
                        width,
                        height,
                    };
                    (cost(&area), area)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let (_, area) = best.expect("there is always a place");
            labels.push(text.at(area));
        }
        if shaper.missing_glyph() {
            return Err(RenderError::MissingGlyph);
        }
        Ok(Self {
            size,
            unit,
            labels,
            graphics: *graphics,
        })
    }

    /// What is drawn over frame `index`.
    pub fn frame(&self, index: usize) -> Vec<Op> {
        let now = index as f32 / THREE_D_FPS as f32;
        let colours = &self.graphics.colours;
        let (ground, ink, accent) = (
            Rgba::of(colours.ground),
            Rgba::of(colours.ink),
            Rgba::of(colours.accent),
        );
        let unit = self.unit;
        let mut ops = Vec::new();
        let shown: Vec<Shown<'_>> = self
            .labels
            .iter()
            .filter_map(|label| {
                // The frame its word falls on already has some of it.
                let come = (now - label.enters + 1.0 / THREE_D_FPS as f32) / COMES;
                let come = come.clamp(0.0, 1.0);
                let come = come * come * (3.0 - 2.0 * come);
                let (seen, place) = match &label.points {
                    None => (1.0, None),
                    Some(points) => {
                        let (x, y, seen) = points.get(index).or(points.last())?;
                        let place = (
                            *x as f32 * self.size.0 as f32,
                            *y as f32 * self.size.1 as f32,
                        );
                        (*seen as f32, Some(place))
                    }
                };
                let much = come * seen;
                (much > 0.004).then_some((label, much, place))
            })
            .collect();
        for (label, much, place) in &shown {
            let Some((x, y)) = *place else { continue };
            let to = (
                x.clamp(label.area.x, label.area.right()),
                y.clamp(label.area.y, label.area.bottom()),
            );
            for (width, colour) in [(8.0, ground.faded(0.7)), (3.5, ink)] {
                ops.push(Op::Line {
                    from: (x, y),
                    to,
                    width: width * unit,
                    colour: colour.faded(*much),
                });
            }
            for (radius, colour) in [(14.0, ground), (9.0, accent)] {
                ops.push(Op::Circle {
                    x,
                    y,
                    radius: radius * unit,
                    colour: colour.faded(*much),
                });
            }
        }
        for (label, much, _) in &shown {
            let area = label.area;
            let radius = match self.graphics.corners {
                Corners::Square => 0.0,
                Corners::Soft => area.height * 0.2,
                Corners::Round => area.height / 2.0,
            };
            ops.push(Op::Rect {
                area,
                radius,
                colour: ground.faded(0.88 * much),
            });
            ops.push(Op::Text {
                face: label.face,
                size: label.size,
                x: area.x + area.width / 2.0,
                y: area.y + label.baseline,
                anchor: Anchor::Centre,
                text: label.text.clone(),
                colour: ink.faded(*much),
            });
        }
        ops
    }

    /// Writes the names over the `frames` frames of `plate` into `sink`, and
    /// finishes it.
    pub fn write(
        &self,
        mut plate: Box<dyn FrameSource>,
        frames: u32,
        mut sink: Box<dyn FrameSink>,
        monitor: &dyn Monitor,
    ) -> Result<(), ComposeError> {
        let whole = Area {
            x: 0.0,
            y: 0.0,
            width: self.size.0 as f32,
            height: self.size.1 as f32,
        };
        let mut renderer = Renderer::new(self.size, whole, self.graphics.type_pair)?;
        let mut last = None;
        for index in 0..frames as usize {
            if monitor.should_stop() {
                return Err(ComposeError::Cancelled);
            }
            // A plate read a frame short holds its last one.
            last = plate.next_frame()?.or(last);
            let under = last.as_ref().ok_or(RenderError::Size)?;
            sink.write(renderer.draw_over(under, &self.frame(index))?)?;
            monitor.progress((index + 1) as f32 / frames as f32);
        }
        sink.finish()?;
        Ok(())
    }
}

/// A text measured, with no place yet.
struct Measured {
    text: String,
    face: Face,
    size: f32,
    baseline: f32,
    enters: f32,
    points: Option<Vec<(f64, f64, f64)>>,
}

impl Measured {
    fn at(self, area: Area) -> Label {
        Label {
            text: self.text,
            face: self.face,
            size: self.size,
            area,
            baseline: self.baseline,
            enters: self.enters,
            points: self.points,
        }
    }
}

fn measure(
    shaper: &mut Shaper,
    track: &NameTrack,
    unit: f32,
    most: f32,
    large: bool,
) -> (f32, f32, Measured) {
    let (face, rule) = match large {
        true => (Face::Display, METRES),
        false => (Face::Text, NAME),
    };
    let pair = shaper.pair();
    let (across, down) = (PAD.0 * unit, PAD.1 * unit);
    let fitted = shaper.fit(face, &track.text, rule.scaled(unit), most - across * 2.0);
    let width = shaper.width(face, fitted.size, &track.text) + across * 2.0;
    let line = fitted.size * face.line_height(pair);
    (
        width.min(most),
        line + down * 2.0,
        Measured {
            text: track.text.clone(),
            face,
            size: fitted.size,
            baseline: down + fitted.size * face.ascent(pair),
            enters: track.enters.as_secs_f32(),
            points: track.points.clone(),
        },
    )
}

/// Where a track's place is in the frames it is seen in, in pixels, with how
/// much of it is seen: a few of them, as it moves little between two.
fn path(track: &NameTrack, size: (u32, u32)) -> Vec<(f32, f32, f32)> {
    const EACH: usize = 5;
    let points = track.points.as_deref().unwrap_or_default();
    let enters = (track.enters.as_secs_f64() * f64::from(THREE_D_FPS)) as usize;
    let after = points.get(enters..).unwrap_or_default();
    let last = after.last().into_iter();
    (after.iter().step_by(EACH).chain(last))
        .filter(|(_, _, seen)| *seen > 0.0)
        .map(|(x, y, seen)| {
            (
                *x as f32 * size.0 as f32,
                *y as f32 * size.1 as f32,
                *seen as f32,
            )
        })
        .collect()
}

/// For how much of its time a place is under `area`, from 0 to 1.
fn covered(area: &Area, path: &[(f32, f32, f32)]) -> f32 {
    let all: f32 = path.iter().map(|(_, _, seen)| seen).sum();
    let under: f32 = (path.iter())
        .filter(|(x, y, _)| {
            (area.x..area.right()).contains(x) && (area.y..area.bottom()).contains(y)
        })
        .map(|(_, _, seen)| seen)
        .sum();
    if all > 0.0 { under / all } else { 0.0 }
}

/// How far from the best distance to its place `area` is on average: near,
/// with a short line between, and above it, where a name is looked for.
fn strays(area: &Area, path: &[(f32, f32, f32)], unit: f32) -> f32 {
    let mut all = 0.0;
    let mut cost = 0.0;
    for (x, y, seen) in path {
        let across = (area.x - x).max(x - area.right()).max(0.0);
        let down = (area.y - y).max(y - area.bottom()).max(0.0);
        let away = across.hypot(down) / unit - AWAY;
        let below = (area.y + area.height / 2.0 - y) / unit;
        let aside = (area.x + area.width / 2.0 - x).abs() / unit;
        all += seen;
        cost += seen
            * (if away > 0.0 { away } else { away * -2.0 }
                + if below > 0.0 { 40.0 } else { 0.0 }
                + aside * 0.15);
    }
    if all > 0.0 { cost / all } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffmpeg::MediaError;
    use bardo_domain::RgbFrame;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    fn track(text: &str, x: f64, y: f64, enters: f64) -> NameTrack {
        NameTrack {
            text: text.to_owned(),
            enters: Duration::from_secs_f64(enters),
            points: Some(vec![(x, y, 1.0); 60]),
            around: None,
        }
    }

    fn names(tracks: &[NameTrack], shape: FrameShape, size: (u32, u32)) -> Names {
        Names::of(tracks, shape, size, &Graphics::default()).unwrap()
    }

    #[test]
    fn names_stand_in_the_room_and_apart() {
        for (shape, size) in [
            (FrameShape::Landscape, (1_920, 1_080)),
            (FrameShape::Vertical, (540, 960)),
        ] {
            let close = [
                "Everest",
                "Lhotse",
                "Nuptse",
                "Makalu",
                "Cho Oyu",
                "Ama Dablam",
            ];
            let tracks: Vec<NameTrack> = close
                .iter()
                .enumerate()
                .map(|(index, name)| track(name, 0.5 + index as f64 * 0.01, 0.5, 0.0))
                .collect();
            let names = names(&tracks, shape, size);
            let room = composed_room(shape);
            let share = size.0 as f32 / shape.size().0 as f32;
            for (index, label) in names.labels.iter().enumerate() {
                let area = label.area;
                assert!(
                    area.x >= room.x * share - 0.5 && area.right() <= room.right() * share + 0.5
                );
                assert!(
                    area.y >= room.y * share - 0.5 && area.bottom() <= room.bottom() * share + 0.5
                );
                for other in &names.labels[index + 1..] {
                    assert_eq!(
                        shared(&area, &other.area),
                        0.0,
                        "{} {}",
                        label.text,
                        other.text
                    );
                }
            }
        }
    }

    #[test]
    fn a_name_waits_for_its_word_and_goes_with_its_place() {
        let mut late = track("Lisboa", 0.5, 0.5, 1.0);
        late.points.as_mut().unwrap()[50].2 = 0.0;
        let metres = NameTrack {
            text: "+60 m".to_owned(),
            enters: Duration::ZERO,
            points: None,
            around: None,
        };
        let names = names(&[late, metres], FrameShape::Landscape, (1_920, 1_080));
        let texts = |index: usize| -> Vec<String> {
            let ops = names.frame(index).into_iter();
            ops.filter_map(|op| match op {
                Op::Text { text, .. } => Some(text),
                _ => None,
            })
            .collect()
        };
        assert_eq!(texts(20), ["+60 m"]);
        assert_eq!(texts(40), ["+60 m", "Lisboa"]);
        assert_eq!(texts(50), ["+60 m"]);
    }

    #[test]
    fn a_name_never_hides_what_it_names() {
        // A place that crosses the frame, as one on a turning model does.
        let sweep = |from: f64, to: f64, y: f64| NameTrack {
            points: Some(
                (0..180)
                    .map(|at| (from + (to - from) * f64::from(at) / 179.0, y, 1.0))
                    .collect(),
            ),
            ..track("Gold eye", 0.0, 0.0, 0.0)
        };
        for (shape, size) in [
            (FrameShape::Landscape, (1_920, 1_080)),
            (FrameShape::Vertical, (1_080, 1_920)),
        ] {
            let mut turning = sweep(0.25, 0.75, 0.45);
            turning.around = Some(match shape {
                FrameShape::Landscape => [0.25, 0.15, 0.75, 0.85],
                _ => [0.1, 0.3, 0.9, 0.6],
            });
            for moving in [turning, sweep(0.3, 0.7, 0.5)] {
                let label = names(std::slice::from_ref(&moving), shape, size).labels[0].clone();
                let over = covered(&label.area, &path(&moving, size));
                assert_eq!(over, 0.0, "{:?}", label.area);
                if let Some([left, top, right, bottom]) = moving.around {
                    let (wide, tall) = (size.0 as f32, size.1 as f32);
                    let around = Area {
                        x: left as f32 * wide,
                        y: top as f32 * tall,
                        width: (right - left) as f32 * wide,
                        height: (bottom - top) as f32 * tall,
                    };
                    assert_eq!(shared(&label.area, &around), 0.0, "{:?}", label.area);
                }
            }
        }
    }

    struct Gray(u32);
    impl FrameSource for Gray {
        fn next_frame(&mut self) -> Result<Option<RgbFrame>, MediaError> {
            self.0 = self.0.saturating_sub(1);
            Ok((self.0 > 0).then(|| RgbFrame {
                width: 192,
                height: 108,
                rgb: vec![120; 192 * 108 * 3],
            }))
        }
    }

    struct Kept(Arc<Mutex<Vec<Vec<u8>>>>);
    impl FrameSink for Kept {
        fn write(&mut self, frame: &[u8]) -> Result<(), MediaError> {
            self.0.lock().unwrap().push(frame.to_vec());
            Ok(())
        }
        fn finish(self: Box<Self>) -> Result<(), MediaError> {
            Ok(())
        }
    }

    #[test]
    fn what_was_drawn_stays_under_the_names() {
        let names = names(
            &[track("Roma", 0.5, 0.5, 0.0)],
            FrameShape::Landscape,
            (192, 108),
        );
        let kept = Arc::new(Mutex::new(Vec::new()));
        names
            .write(Box::new(Gray(20)), 24, Box::new(Kept(kept.clone())), &())
            .unwrap();
        let frames = kept.lock().unwrap();
        // One came short: the last one holds.
        assert_eq!(frames.len(), 24);
        assert_eq!(frames[20][..4], [120, 120, 120, 255]);
        assert_ne!(frames[20], [120, 120, 120, 255].repeat(192 * 108));
    }
}
