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
/// Between a name and its place, nearest first.
const AWAY: [f32; 4] = [70.0, 110.0, 160.0, 230.0];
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
        let middles: Vec<(f32, f32)> = pointing.iter().map(|track| middle(track, size)).collect();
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
        for (index, track) in pointing.iter().enumerate() {
            let (width, height, text) = measure(&mut shaper, track, unit, room.width, false);
            let at = middles[index];
            let mut best: Option<(f32, Area)> = None;
            for (rank, away) in AWAY.iter().enumerate() {
                let away = away * unit;
                // Above first, where a name on a map is looked for.
                let sides = [
                    (-width / 2.0, -away - height),
                    (away * 0.7, -away * 0.7 - height),
                    (-away * 0.7 - width, -away * 0.7 - height),
                    (away, -height / 2.0),
                    (-away - width, -height / 2.0),
                    (-width / 2.0, away),
                    (away * 0.7, away * 0.7),
                    (-away * 0.7 - width, away * 0.7),
                ];
                for (order, (right, down)) in sides.iter().enumerate() {
                    let wanted = (at.0 + right, at.1 + down);
                    let area = Area {
                        x: wanted.0.clamp(room.x, (room.right() - width).max(room.x)),
                        y: wanted.1.clamp(room.y, (room.bottom() - height).max(room.y)),
                        width,
                        height,
                    };
                    let moved = (area.x - wanted.0).hypot(area.y - wanted.1) / unit;
                    let near = wider(&area, APART * unit);
                    let over: f32 = labels.iter().map(|label| shared(&near, &label.area)).sum();
                    let hides = middles
                        .iter()
                        .filter(|(x, y)| {
                            (near.x..near.right()).contains(x)
                                && (near.y..near.bottom()).contains(y)
                        })
                        .count();
                    let cost = over / (unit * unit)
                        + hides as f32 * 4_000.0
                        + moved * 2.0
                        + (rank * 8 + order) as f32;
                    if best.is_none_or(|(least, _)| cost < least) {
                        best = Some((cost, area));
                    }
                }
            }
            let (_, area) = best.expect("there is always a side");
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

/// Where a track is for most of the time it is seen, in pixels.
fn middle(track: &NameTrack, size: (u32, u32)) -> (f32, f32) {
    let points = track.points.iter().flatten();
    let enters = (track.enters.as_secs_f64() * f64::from(THREE_D_FPS)) as usize;
    let (x, y, all) = points
        .skip(enters)
        .fold((0.0, 0.0, 0.0), |(x, y, all), (at_x, at_y, seen)| {
            (x + at_x * seen, y + at_y * seen, all + seen)
        });
    let share = |sum: f64| if all > 0.0 { sum / all } else { 0.5 };
    (
        share(x) as f32 * size.0 as f32,
        share(y) as f32 * size.1 as f32,
    )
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
