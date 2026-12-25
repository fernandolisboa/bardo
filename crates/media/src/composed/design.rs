//! The designs laid out (docs/spec/composed-scenes.md § *Drawing and
//! the clip*): a [`Layout`] places a composition's texts and shapes once
//! for a clip, in the composed room of the frame's shape, and
//! [`Layout::frame`] gives the display list at any time, a pure function
//! of the time. Tall rules below a square, wide rules from it.

use std::sync::Arc;
use std::time::Duration;

use bardo_domain::{
    Body, COUNT, Composition, ContentLanguage, Corners, Decimal, ENTRANCE, ElementMotion, Entrance,
    FrameShape, Graphics, LineWeight, PosedCharacter, TypePair, caption_band, card_room,
};
use tiny_skia::Pixmap;

use super::display::{Anchor, Area, Op, Rgba};
use super::figure::{Figure, Place};
use super::text::{Face, FitRule, Fitted, Shaper};

/// The rules every text of a design is fitted by: a size, a floor and how
/// many lines it may take, in pixels of a frame 1080 on its short side.
pub mod rules {
    use super::FitRule;

    /// A title above a design.
    pub const TITLE: FitRule = FitRule::new(76.0, 30.0, 2);
    /// The title of the `title` design.
    pub const BIG_TITLE: FitRule = FitRule::new(128.0, 30.0, 2);
    pub const SUBTITLE: FitRule = FitRule::new(42.0, 20.0, 2);
    pub const FOOTNOTE: FitRule = FitRule::new(26.0, 14.0, 2);
    /// A key number with its prefix.
    pub const NUMBER: FitRule = FitRule::new(280.0, 56.0, 1);
    pub const NUMBER_UNIT: FitRule = FitRule::new(52.0, 22.0, 1);
    pub const CAPTION: FitRule = FitRule::new(38.0, 18.0, 2);
    /// A comparison's unit, under its title.
    pub const UNIT: FitRule = FitRule::new(32.0, 16.0, 1);
    pub const BAR_LABEL: FitRule = FitRule::new(36.0, 14.0, 1);
    /// A bar's label in a wide frame, in its narrower column.
    pub const BAR_LABEL_WIDE: FitRule = FitRule::new(36.0, 14.0, 2);
    pub const BAR_VALUE: FitRule = FitRule::new(44.0, 18.0, 1);
    pub const LIST_LINE: FitRule = FitRule::new(44.0, 16.0, 2);
    pub const WHEN: FitRule = FitRule::new(44.0, 16.0, 1);
    pub const EVENT: FitRule = FitRule::new(30.0, 12.0, 2);
    /// An event's text in a wide frame, in a box two events wide.
    pub const EVENT_WIDE: FitRule = FitRule::new(30.0, 12.0, 3);
    /// The title and the footnote beside a character in a square frame, in
    /// their narrow column.
    pub const TITLE_NARROW: FitRule = FitRule::new(76.0, 24.0, 3);
    pub const FOOTNOTE_NARROW: FitRule = FitRule::new(26.0, 14.0, 3);
    pub const QUOTE: FitRule = FitRule::new(58.0, 18.0, 5);
    pub const BY: FitRule = FitRule::new(38.0, 16.0, 2);
    pub const ROLE: FitRule = FitRule::new(30.0, 14.0, 1);
}

/// The part of a frame of `shape` a composed scene draws in: the end
/// card's room, clear of each network's buttons, and above the shape's
/// caption band, so captions show over it as over any scene.
pub fn composed_room(shape: FrameShape) -> Area {
    let card = card_room(shape);
    let (_, height) = shape.size();
    let band = (f64::from(height) * (1.0 - caption_band(shape))).round() as u32;
    let bottom = card.bottom().min(band);
    Area {
        x: card.x as f32,
        y: card.y as f32,
        width: card.width as f32,
        height: bottom.saturating_sub(card.y) as f32,
    }
}

/// What a composed clip is drawn from.
#[derive(Debug, Clone, Copy)]
pub struct ComposedScene<'a> {
    pub composition: &'a Composition,
    pub graphics: &'a Graphics,
    pub language: ContentLanguage,
    pub shape: FrameShape,
    /// When each element enters, in the composition's order
    /// ([`Composition::elements`], timed by [`bardo_domain::entrances`]).
    pub entrances: &'a [Entrance],
}

/// How far an element is at a time.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Progress {
    /// 0 to 1, eased out over the entrance.
    enter: f32,
    /// 0 to 1, eased out over a count.
    count: f64,
    /// Past 1 on the way, then 1: a dot's pop.
    pop: f32,
}

impl Progress {
    const SETTLED: Progress = Progress {
        enter: 1.0,
        count: 1.0,
        pop: 1.0,
    };
}

/// How a piece moves in as it enters.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Slide {
    /// Rises this far into place.
    Up(f32),
    /// Comes in from this far to the left.
    Right(f32),
    Still,
}

#[derive(Debug, Clone, PartialEq)]
enum Shape {
    Text {
        face: Face,
        size: f32,
        x: f32,
        y: f32,
        anchor: Anchor,
        text: String,
    },
    /// A number that counts up from 0 as its element counts (when
    /// `counts`), after a fixed prefix.
    Number {
        size: f32,
        x: f32,
        y: f32,
        anchor: Anchor,
        prefix: String,
        value: Decimal,
        grouping: bool,
        counts: bool,
    },
    Rect {
        area: Area,
        radius: f32,
    },
    /// A bar that grows from its left edge as its element counts.
    Bar {
        area: Area,
        radius: f32,
    },
    /// A dot that pops in.
    Dot {
        x: f32,
        y: f32,
        radius: f32,
    },
    /// A timeline's line, drawn up to each event's stop as it enters.
    Reach {
        from: (f32, f32),
        stops: Vec<(f32, f32)>,
        elements: Vec<usize>,
        thickness: f32,
    },
}

#[derive(Debug, Clone, PartialEq)]
struct Piece {
    /// The element it enters with; `None`: in place from the first frame.
    element: Option<usize>,
    slide: Slide,
    colour: Rgba,
    shape: Shape,
}

/// A composition laid out for one frame shape.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    size: (u32, u32),
    room: Area,
    ground: (Rgba, Rgba),
    pieces: Vec<Piece>,
    entrances: Vec<Entrance>,
    language: ContentLanguage,
    pair: TypePair,
    /// The texts that did not hold at their floor (cut by the room).
    misfits: Vec<String>,
    /// The character and what is behind it, in its own design.
    figure: Option<Arc<Figure>>,
}

impl Layout {
    /// Lays `scene` out, measuring its texts with `shaper` (of the
    /// graphics' type pair).
    pub fn new(scene: &ComposedScene, shaper: &mut Shaper) -> Layout {
        Self::laid_out(scene, shaper, |builder| {
            builder.lay_out(scene.composition);
        })
    }

    /// A sample of a scene's graphics (#504): `title` and `subtitle` as a
    /// chapter opening over (beside, in a wide frame) the bars of `scene`,
    /// so every colour, both faces, the corners and the line weight show
    /// in one frame.
    pub fn sample(
        scene: &ComposedScene,
        title: &str,
        subtitle: &str,
        shaper: &mut Shaper,
    ) -> Layout {
        Self::laid_out(scene, shaper, |builder| {
            let (room, tall) = (builder.room, builder.tall);
            let (opening, bars) = match tall {
                true => (
                    Area {
                        height: room.height * 0.44,
                        ..room
                    },
                    Area {
                        y: room.y + room.height * 0.48,
                        height: room.height * 0.52,
                        ..room
                    },
                ),
                false => (
                    Area {
                        width: room.width * 0.46,
                        ..room
                    },
                    Area {
                        x: room.x + room.width * 0.52,
                        width: room.width * 0.48,
                        ..room
                    },
                ),
            };
            builder.title_design(title, Some(subtitle), opening);
            // The bars stack in a half as in a tall frame.
            (builder.room, builder.tall) = (bars, true);
            builder.lay_out(scene.composition);
            (builder.room, builder.tall) = (room, tall);
        })
    }

    fn laid_out(scene: &ComposedScene, shaper: &mut Shaper, lay: impl Fn(&mut Builder)) -> Layout {
        let colours = scene.graphics.colours;
        let ground = Rgba::of(colours.ground);
        let mut builder = Builder {
            shaper,
            shape: scene.shape,
            ground,
            unit: scene.shape.size().0.min(scene.shape.size().1) as f32 / 1080.0,
            room: composed_room(scene.shape),
            tall: scene.shape.size().0 < scene.shape.size().1,
            ink: Rgba::of(colours.ink),
            accent: Rgba::of(colours.accent),
            muted: Rgba::of(colours.muted),
            corners: scene.graphics.corners,
            weight: scene.graphics.weight,
            language: scene.language,
            pieces: Vec::new(),
            misfits: Vec::new(),
            squeeze: 1.0,
            overflow: false,
        };
        // Laid out again with the title and footnote smaller while the
        // body does not fit the height they leave it.
        loop {
            lay(&mut builder);
            if !builder.overflow {
                break;
            }
            if builder.squeeze <= 0.3 {
                builder
                    .misfits
                    .push("the elements are taller than the room".to_owned());
                break;
            }
            builder.squeeze *= 0.8;
            builder.pieces.clear();
            builder.misfits.clear();
            builder.overflow = false;
        }
        let misfits = builder.misfits;
        Layout {
            size: scene.shape.size(),
            room: builder.room,
            ground: (ground, colours.ground_end.map(Rgba::of).unwrap_or(ground)),
            pieces: builder.pieces,
            entrances: scene.entrances.to_vec(),
            language: scene.language,
            pair: scene.graphics.type_pair,
            misfits,
            figure: None,
        }
    }

    /// Whether it has no text at all: a character with none stands in the
    /// middle of the frame.
    pub fn is_bare(&self) -> bool {
        self.pieces.is_empty()
    }

    /// The layout with `figure` behind its texts.
    pub fn with_figure(mut self, figure: Figure) -> Layout {
        self.figure = Some(Arc::new(figure));
        self
    }

    /// The pictures its frames draw ([`Op::Picture`]).
    pub(super) fn pictures(&self) -> Arc<Vec<Pixmap>> {
        self.figure
            .as_ref()
            .map(|figure| figure.pictures())
            .unwrap_or_default()
    }

    /// The frame's width and height.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Where it draws; nothing is drawn outside it but the ground and a
    /// character's pictures.
    pub fn room(&self) -> Area {
        self.room
    }

    pub fn type_pair(&self) -> TypePair {
        self.pair
    }

    /// Whether every text held at its floor or above; one that did not is
    /// cut by the room.
    pub fn fits(&self) -> bool {
        self.misfits.is_empty()
    }

    /// The texts that did not hold at their floor.
    pub fn misfits(&self) -> &[String] {
        &self.misfits
    }

    fn progress(&self, element: Option<usize>, t: Duration) -> Option<Progress> {
        let Some(element) = element else {
            return Some(Progress::SETTLED);
        };
        match self.entrances.get(element) {
            None | Some(Entrance::Settled) => Some(Progress::SETTLED),
            Some(Entrance::At { time, .. }) if t < *time => None,
            Some(Entrance::At { time, motion: _ }) => {
                let since = (t - *time).as_secs_f64();
                Some(Progress {
                    enter: ease_out(since / ENTRANCE.as_secs_f64()) as f32,
                    count: ease_out(since / COUNT.as_secs_f64()),
                    pop: back_out(since / ENTRANCE.as_secs_f64()) as f32,
                })
            }
        }
    }

    /// When every element has settled: from then on every frame is the
    /// same.
    pub fn settled_at(&self) -> Duration {
        self.entrances
            .iter()
            .map(|entrance| match entrance {
                Entrance::At { time, motion } => *time + motion_length(*motion),
                Entrance::Settled => Duration::ZERO,
            })
            .max()
            .unwrap_or_default()
    }

    /// The display list at `t` from the scene's start.
    pub fn frame(&self, t: Duration) -> Vec<Op> {
        let mut ops = vec![Op::Ground {
            top: self.ground.0,
            bottom: self.ground.1,
        }];
        if let Some(figure) = &self.figure {
            figure.draw(t, &mut ops);
        }
        for piece in &self.pieces {
            let Some(progress) = self.progress(piece.element, t) else {
                continue;
            };
            let (dx, dy) = match piece.slide {
                Slide::Up(distance) => (0.0, (1.0 - progress.enter) * distance),
                Slide::Right(distance) => (-(1.0 - progress.enter) * distance, 0.0),
                Slide::Still => (0.0, 0.0),
            };
            let colour = piece.colour.faded(progress.enter);
            if colour.3 == 0 {
                continue;
            }
            match &piece.shape {
                Shape::Text {
                    face,
                    size,
                    x,
                    y,
                    anchor,
                    text,
                } => ops.push(Op::Text {
                    face: *face,
                    size: *size,
                    x: x + dx,
                    y: y + dy,
                    anchor: *anchor,
                    text: text.clone(),
                    colour,
                }),
                Shape::Number {
                    size,
                    x,
                    y,
                    anchor,
                    prefix,
                    value,
                    grouping,
                    counts,
                } => {
                    let shown = if *counts {
                        counted(value, progress.count)
                    } else {
                        value.clone()
                    };
                    ops.push(Op::Text {
                        face: Face::Display,
                        size: *size,
                        x: x + dx,
                        y: y + dy,
                        anchor: *anchor,
                        text: format!("{prefix}{}", shown.written(self.language, *grouping)),
                        colour,
                    });
                }
                Shape::Rect { area, radius } => ops.push(Op::Rect {
                    area: Area {
                        x: area.x + dx,
                        y: area.y + dy,
                        ..*area
                    },
                    radius: *radius,
                    colour,
                }),
                Shape::Bar { area, radius } => {
                    let width = area.width * progress.count as f32;
                    if width >= 0.5 {
                        ops.push(Op::Rect {
                            area: Area {
                                x: area.x + dx,
                                y: area.y + dy,
                                width,
                                height: area.height,
                            },
                            radius: radius.min(width / 2.0),
                            colour,
                        });
                    }
                }
                Shape::Dot { x, y, radius } => {
                    let radius = radius * progress.pop;
                    if radius > 0.0 {
                        ops.push(Op::Circle {
                            x: *x,
                            y: *y,
                            radius,
                            colour,
                        });
                    }
                }
                Shape::Reach {
                    from,
                    stops,
                    elements,
                    thickness,
                } => {
                    // To the last stop entered, part of the way while its
                    // event comes in.
                    let mut reached = None;
                    for (index, element) in elements.iter().enumerate() {
                        if let Some(progress) = self.progress(Some(*element), t) {
                            reached = Some((index, progress.enter));
                        }
                    }
                    if let Some((index, enter)) = reached {
                        let previous = if index == 0 { *from } else { stops[index - 1] };
                        let stop = stops[index];
                        let end = (
                            previous.0 + (stop.0 - previous.0) * enter,
                            previous.1 + (stop.1 - previous.1) * enter,
                        );
                        let half = thickness / 2.0;
                        ops.push(Op::Rect {
                            area: Area {
                                x: from.0 - half,
                                y: from.1 - half,
                                width: end.0 - from.0 + thickness,
                                height: end.1 - from.1 + thickness,
                            },
                            radius: half,
                            colour,
                        });
                    }
                }
            }
        }
        ops
    }
}

fn motion_length(motion: ElementMotion) -> Duration {
    match motion {
        ElementMotion::Entrance => ENTRANCE,
        ElementMotion::Count => COUNT,
    }
}

/// 0 at 0, 1 from 1 on, eased out (cubic) between.
pub fn ease_out(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(3)
}

/// 0 at 0, past 1 (about 10%) on the way, 1 from 1 on: ease-out-back.
pub fn back_out(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    let (c1, c3) = (1.701_58, 2.701_58);
    (1.0 + c3 * (x - 1.0).powi(3) + c1 * (x - 1.0).powi(2)).max(0.0)
}

/// `value` counted `share` of the way up from 0, with as many decimals as
/// it was written with; the whole of it at 1, exactly as written.
pub fn counted(value: &Decimal, share: f64) -> Decimal {
    if share >= 1.0 {
        return value.clone();
    }
    let text = value.as_str();
    let decimals = text
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    // At most 15 significant digits: exact in a float.
    let whole: u64 = digits.parse().unwrap_or(0);
    let shown = (whole as f64 * share.max(0.0)).floor() as u64;
    let scale = 10_u64.pow(decimals as u32);
    let text = match decimals {
        0 => shown.to_string(),
        _ => format!(
            "{}.{:0width$}",
            shown / scale,
            shown % scale,
            width = decimals
        ),
    };
    Decimal::parse(&text).unwrap_or_else(|_| value.clone())
}

/// Between the start of a character's line and its text: its dot.
const DOT_COLUMN: f32 = 40.0;

/// Lays out one composition, piece by piece.
struct Builder<'s> {
    shaper: &'s mut Shaper,
    shape: FrameShape,
    ground: Rgba,
    unit: f32,
    room: Area,
    tall: bool,
    ink: Rgba,
    accent: Rgba,
    muted: Rgba,
    corners: Corners,
    weight: LineWeight,
    language: ContentLanguage,
    pieces: Vec<Piece>,
    misfits: Vec<String>,
    /// What the title, the comparison's unit and the footnote are sized
    /// by: below 1 when the body did not fit the room's height beside
    /// them.
    squeeze: f32,
    /// Whether a body's elements, at their floors, were taller than the
    /// room left for them.
    overflow: bool,
}

/// A fitted text and the face it is in.
struct Block {
    face: Face,
    fitted: Fitted,
}

impl Block {
    fn size(&self) -> f32 {
        self.fitted.size
    }
}

impl Builder<'_> {
    fn u(&self, pixels: f32) -> f32 {
        pixels * self.unit
    }

    fn fit(&mut self, face: Face, text: &str, rule: FitRule, width: f32) -> Block {
        let rule = FitRule {
            floor: rule.floor * face.floor_share(self.shaper.pair()),
            ..rule
        };
        let fitted = self.shaper.fit(face, text, rule.scaled(self.unit), width);
        if !fitted.fits {
            self.misfits
                .push(format!("{face:?} {} {text}", fitted.size));
        }
        Block { face, fitted }
    }

    /// Fitted as `rule` says with its size `scale` times smaller, never
    /// under its floor.
    /// `text` with every digit the display face's widest: what a number
    /// is fitted on, so that none of the numbers it counts through is
    /// wider than the room it was given.
    fn widest_digits(&mut self, text: &str) -> String {
        let widest = ('0'..='9')
            .map(|digit| {
                (
                    digit,
                    self.shaper.width(Face::Display, 100.0, &digit.to_string()),
                )
            })
            .fold(
                ('0', f32::MIN),
                |best, next| if next.1 > best.1 { next } else { best },
            )
            .0;
        text.chars()
            .map(|c| if c.is_ascii_digit() { widest } else { c })
            .collect()
    }

    /// The width of a block's widest line.
    fn block_width(&mut self, block: &Block) -> f32 {
        let (face, size) = (block.face, block.size());
        block
            .fitted
            .lines
            .iter()
            .map(|line| self.shaper.width(face, size, line))
            .fold(0.0, f32::max)
    }

    fn fit_scaled(
        &mut self,
        face: Face,
        text: &str,
        rule: FitRule,
        scale: f32,
        width: f32,
    ) -> Block {
        let scaled = FitRule::new(
            (rule.nominal * scale).max(rule.floor * face.floor_share(self.shaper.pair())),
            rule.floor,
            rule.lines,
        );
        self.fit(face, text, scaled, width)
    }

    /// From a block's top to its last line's bottom.
    fn height(&self, block: &Block) -> f32 {
        let pair = self.shaper.pair();
        let lines = block.fitted.lines.len().max(1) as f32;
        block.size() * (block.face.ascent(pair) + 0.3)
            + (lines - 1.0) * block.size() * block.face.line_height(pair)
    }

    /// The baseline of a block's first line set with its top at `top`.
    fn baseline(&self, block: &Block, top: f32) -> f32 {
        top + block.size() * block.face.ascent(self.shaper.pair())
    }

    /// Places `block`'s lines with the top at `top`.
    fn place(
        &mut self,
        block: &Block,
        (x, top, anchor): (f32, f32, Anchor),
        element: Option<usize>,
        slide: Slide,
        colour: Rgba,
    ) {
        let first = self.baseline(block, top);
        let step = block.size() * block.face.line_height(self.shaper.pair());
        for (index, line) in block.fitted.lines.iter().enumerate() {
            self.pieces.push(Piece {
                element,
                slide,
                colour,
                shape: Shape::Text {
                    face: block.face,
                    size: block.size(),
                    x,
                    y: first + index as f32 * step,
                    anchor,
                    text: line.clone(),
                },
            });
        }
    }

    fn radius(&self, height: f32) -> f32 {
        match self.corners {
            Corners::Square => 0.0,
            Corners::Soft => height * 0.25,
            Corners::Round => height / 2.0,
        }
    }

    fn line(&self, pixels: f32) -> f32 {
        self.u(pixels)
            * match self.weight {
                LineWeight::Thin => 0.5,
                LineWeight::Regular => 1.0,
                LineWeight::Bold => 1.75,
            }
    }

    fn rise(&self) -> Slide {
        Slide::Up(self.u(36.0))
    }

    fn lay_out(&mut self, composition: &Composition) {
        if let Body::Character(character) = &composition.body {
            self.beside_character(composition, character);
            return;
        }
        let room = self.room;
        // The footnote sits at the room's bottom from the first frame.
        let mut bottom = room.bottom();
        if let Some(footnote) = &composition.footnote {
            let block = self.fit_scaled(
                Face::Text,
                footnote,
                rules::FOOTNOTE,
                self.squeeze,
                room.width,
            );
            let top = room.bottom() - self.height(&block);
            let muted = self.muted;
            self.place(
                &block,
                (room.x, top, Anchor::Left),
                None,
                Slide::Still,
                muted,
            );
            bottom = top - self.u(24.0) * self.squeeze;
        }
        let mut element = 0;
        match &composition.body {
            Body::Title {
                subtitle,
                subtitle_cue: _,
            } => {
                let area = Area {
                    height: bottom - room.y,
                    ..room
                };
                self.title_design(
                    composition.title.as_deref().unwrap_or_default(),
                    subtitle.as_deref(),
                    area,
                );
                return;
            }
            Body::Quote(quote) => {
                let area = Area {
                    height: bottom - room.y,
                    ..room
                };
                self.quote(&quote.text, &quote.by, quote.role.as_deref(), area);
                return;
            }
            _ => {}
        }
        let mut top = room.y;
        if let Some(title) = &composition.title {
            let block =
                self.fit_scaled(Face::Display, title, rules::TITLE, self.squeeze, room.width);
            let (ink, rise) = (self.ink, self.rise());
            self.place(&block, (room.x, top, Anchor::Left), Some(0), rise, ink);
            top += self.height(&block) + self.u(30.0) * self.squeeze;
            element = 1;
        }
        match &composition.body {
            Body::KeyNumber(number) => {
                let area = Area {
                    y: top,
                    height: bottom - top,
                    ..room
                };
                self.key_number(number, element, area);
            }
            Body::Comparison {
                items,
                unit,
                grouping,
            } => {
                if let Some(unit) = unit {
                    let block =
                        self.fit_scaled(Face::Text, unit, rules::UNIT, self.squeeze, room.width);
                    let (muted, rise) = (self.muted, self.rise());
                    self.place(
                        &block,
                        (room.x, top, Anchor::Left),
                        Some(element),
                        rise,
                        muted,
                    );
                    top += self.height(&block) + self.u(28.0) * self.squeeze;
                }
                let area = Area {
                    y: top,
                    height: bottom - top,
                    ..room
                };
                self.comparison(items, *grouping, element, area);
            }
            Body::RankedList {
                items,
                numbered,
                descending,
            } => {
                let area = Area {
                    y: top,
                    height: bottom - top,
                    ..room
                };
                let lines: Vec<&str> = items.iter().map(|line| line.text.as_str()).collect();
                self.ranked_list(&lines, *numbered, *descending, element, area);
            }
            Body::Timeline { items } => {
                let area = Area {
                    y: top,
                    height: bottom - top,
                    ..room
                };
                let events: Vec<(&str, &str)> = items
                    .iter()
                    .map(|event| (event.when.as_str(), event.text.as_str()))
                    .collect();
                match self.tall {
                    true => self.timeline_tall(&events, element, area),
                    false => self.timeline_wide(&events, element, area),
                }
            }
            Body::Title { .. } | Body::Quote(_) | Body::Character(_) => {}
        }
    }

    /// A chapter opening: an accent rule, the title and its subtitle,
    /// centred.
    fn title_design(&mut self, title: &str, subtitle: Option<&str>, area: Area) {
        let mut scale = 1.0;
        let before = self.misfits.len();
        let (title, subtitle, height, rule, gap) = loop {
            let title = self.fit_scaled(Face::Display, title, rules::BIG_TITLE, scale, area.width);
            let subtitle = subtitle.map(|subtitle| {
                self.fit_scaled(Face::Text, subtitle, rules::SUBTITLE, scale, area.width)
            });
            let rule = (self.u(120.0), self.line(10.0));
            let gap = self.u(32.0);
            let mut height = rule.1 + gap + self.height(&title);
            if let Some(subtitle) = &subtitle {
                height += self.u(24.0) + self.height(subtitle);
            }
            if height > area.height && scale > 0.3 {
                scale *= (area.height / height).max(0.5) * 0.98;
                self.misfits.truncate(before);
                continue;
            }
            self.overflow |= height > area.height + 0.5;
            break (title, subtitle, height, rule, gap);
        };
        let mut top = area.y + ((area.height - height) / 2.0).max(0.0);
        let centre = area.centre_x();
        let (ink, muted, accent, rise) = (self.ink, self.muted, self.accent, self.rise());
        self.pieces.push(Piece {
            element: Some(0),
            slide: rise,
            colour: accent,
            shape: Shape::Rect {
                area: Area {
                    x: centre - rule.0 / 2.0,
                    y: top,
                    width: rule.0,
                    height: rule.1,
                },
                radius: self.radius(rule.1),
            },
        });
        top += rule.1 + gap;
        self.place(&title, (centre, top, Anchor::Centre), Some(0), rise, ink);
        top += self.height(&title) + self.u(24.0);
        if let Some(subtitle) = &subtitle {
            self.place(
                subtitle,
                (centre, top, Anchor::Centre),
                Some(1),
                rise,
                muted,
            );
        }
    }

    /// One number, big, with its unit and caption under it, centred.
    fn key_number(&mut self, number: &bardo_domain::KeyNumber, element: usize, area: Area) {
        let prefix = number.prefix.as_deref().map_or(String::new(), |prefix| {
            match prefix.chars().last().is_some_and(char::is_alphanumeric) {
                true => format!("{prefix}\u{a0}"),
                false => prefix.to_owned(),
            }
        });
        let settled = format!(
            "{prefix}{}",
            number.value.written(self.language, number.grouping)
        );
        let measured = match number.count {
            true => self.widest_digits(&settled),
            false => settled.clone(),
        };
        let mut scale = 1.0;
        let before = self.misfits.len();
        let (big, unit, caption, height) = loop {
            let big = self.fit_scaled(Face::Display, &measured, rules::NUMBER, scale, area.width);
            let unit = number.unit.as_deref().map(|unit| {
                self.fit_scaled(Face::Text, unit, rules::NUMBER_UNIT, scale, area.width)
            });
            let caption = number.caption.as_deref().map(|caption| {
                self.fit_scaled(Face::Text, caption, rules::CAPTION, scale, area.width)
            });
            let mut height = self.height(&big);
            if let Some(unit) = &unit {
                height += self.u(12.0) + self.height(unit);
            }
            if let Some(caption) = &caption {
                height += self.u(24.0) + self.height(caption);
            }
            if height > area.height && scale > 0.3 {
                scale *= (area.height / height).max(0.5) * 0.98;
                self.misfits.truncate(before);
                continue;
            }
            self.overflow |= height > area.height + 0.5;
            break (big, unit, caption, height);
        };
        let mut top = area.y + ((area.height - height) / 2.0).max(0.0);
        let centre = area.centre_x();
        let (ink, muted, accent, rise) = (self.ink, self.muted, self.accent, self.rise());
        self.pieces.push(Piece {
            element: Some(element),
            slide: rise,
            colour: accent,
            shape: Shape::Number {
                size: big.size(),
                x: centre,
                y: self.baseline(&big, top),
                anchor: Anchor::Centre,
                prefix,
                value: number.value.clone(),
                grouping: number.grouping,
                counts: number.count,
            },
        });
        top += self.height(&big);
        if let Some(unit) = &unit {
            top += self.u(12.0);
            self.place(
                unit,
                (centre, top, Anchor::Centre),
                Some(element),
                rise,
                ink,
            );
            top += self.height(unit);
        }
        if let Some(caption) = &caption {
            top += self.u(24.0);
            self.place(
                caption,
                (centre, top, Anchor::Centre),
                Some(element),
                rise,
                muted,
            );
        }
    }

    /// Bars that grow from 0, the longest the largest value; in a tall
    /// frame each bar under its label and number, in a wide one label,
    /// bar and number on one row.
    fn comparison(
        &mut self,
        items: &[bardo_domain::Bar],
        grouping: bool,
        first: usize,
        area: Area,
    ) {
        let largest = items
            .iter()
            .map(|bar| as_float(&bar.value))
            .fold(0.0_f64, f64::max);
        let share = |bar: &bardo_domain::Bar| match largest > 0.0 {
            true => (as_float(&bar.value) / largest) as f32,
            false => 0.0,
        };
        let count = items.len() as f32;
        let (label_width, value_width, bar_x, bar_width) = match self.tall {
            true => (area.width * 0.6, area.width * 0.38, area.x, area.width),
            false => (
                area.width * 0.3,
                area.width * 0.2,
                area.x + area.width * 0.32,
                area.width * 0.46,
            ),
        };
        let label_rule = match self.tall {
            true => rules::BAR_LABEL,
            false => rules::BAR_LABEL_WIDE,
        };
        // Sized down together when the rows do not fit the area.
        let mut scale = 1.0;
        let before = self.misfits.len();
        loop {
            let rows: Vec<(Block, Block)> = items
                .iter()
                .map(|bar| {
                    let label =
                        self.fit_scaled(Face::Text, &bar.label, label_rule, scale, label_width);
                    let written = bar.value.written(self.language, grouping);
                    let measured = self.widest_digits(&written);
                    let value = self.fit_scaled(
                        Face::Display,
                        &measured,
                        rules::BAR_VALUE,
                        scale,
                        value_width,
                    );
                    (label, value)
                })
                .collect();
            let bar_height = self.u(44.0) * scale;
            let (gap, inner) = (self.u(30.0) * scale, self.u(10.0) * scale);
            let row_height = |builder: &Self, (label, value): &(Block, Block)| {
                let text = builder.height(label).max(builder.height(value));
                match builder.tall {
                    true => text + inner + bar_height,
                    false => text.max(bar_height),
                }
            };
            let total: f32 =
                rows.iter().map(|row| row_height(self, row)).sum::<f32>() + gap * (count - 1.0);
            if total > area.height && scale > 0.3 {
                scale *= (area.height / total).max(0.5) * 0.98;
                // The fits of this pass do not count.
                self.misfits.truncate(before);
                continue;
            }
            self.overflow |= total > area.height + 0.5;
            let mut top = area.y + ((area.height - total) / 2.0).max(0.0);
            let (ink, muted, accent, rise) = (self.ink, self.muted, self.accent, self.rise());
            for (index, (bar, row)) in items.iter().zip(&rows).enumerate() {
                let element = Some(first + index);
                let height = row_height(self, row);
                let (label, value) = row;
                let (text_top, bar_top) = match self.tall {
                    true => {
                        let text = self.height(label).max(self.height(value));
                        (top, top + text + inner)
                    }
                    false => (top, top + (height - bar_height) / 2.0),
                };
                let middle = |builder: &Self, block: &Block| match builder.tall {
                    true => text_top,
                    false => top + (height - builder.height(block)) / 2.0,
                };
                let label_top = middle(self, label);
                self.place(label, (area.x, label_top, Anchor::Left), element, rise, ink);
                let value_top = middle(self, value);
                self.pieces.push(Piece {
                    element,
                    slide: rise,
                    colour: accent,
                    shape: Shape::Number {
                        size: value.size(),
                        x: area.right(),
                        y: self.baseline(value, value_top),
                        anchor: Anchor::Right,
                        prefix: String::new(),
                        value: bar.value.clone(),
                        grouping,
                        counts: true,
                    },
                });
                let track = Area {
                    x: bar_x,
                    y: bar_top,
                    width: bar_width,
                    height: bar_height,
                };
                let radius = self.radius(bar_height);
                self.pieces.push(Piece {
                    element,
                    slide: Slide::Still,
                    colour: muted.faded(0.25),
                    shape: Shape::Rect {
                        area: track,
                        radius,
                    },
                });
                self.pieces.push(Piece {
                    element,
                    slide: Slide::Still,
                    colour: accent,
                    shape: Shape::Bar {
                        area: Area {
                            width: bar_width * share(bar),
                            ..track
                        },
                        radius,
                    },
                });
                top += height + gap;
            }
            return;
        }
    }

    /// Lines that slide in, each after its number or a dot.
    fn ranked_list(
        &mut self,
        lines: &[&str],
        numbered: bool,
        descending: bool,
        first: usize,
        area: Area,
    ) {
        let column = self.u(76.0);
        let width = area.width - column;
        let count = lines.len();
        let mut scale = 1.0;
        let before = self.misfits.len();
        loop {
            let blocks: Vec<Block> = lines
                .iter()
                .map(|line| self.fit_scaled(Face::Text, line, rules::LIST_LINE, scale, width))
                .collect();
            let gap = self.u(28.0) * scale;
            let total: f32 = blocks.iter().map(|block| self.height(block)).sum::<f32>()
                + gap * (count as f32 - 1.0);
            if total > area.height && scale > 0.3 {
                scale *= (area.height / total).max(0.5) * 0.98;
                self.misfits.truncate(before);
                continue;
            }
            self.overflow |= total > area.height + 0.5;
            let mut top = area.y + ((area.height - total) / 2.0).max(0.0);
            let (ink, accent) = (self.ink, self.accent);
            let slide = Slide::Right(self.u(48.0));
            for (index, block) in blocks.iter().enumerate() {
                let element = Some(first + index);
                let first_line = self.baseline(block, top);
                match numbered {
                    true => {
                        let rank = if descending { count - index } else { index + 1 };
                        self.pieces.push(Piece {
                            element,
                            slide,
                            colour: accent,
                            shape: Shape::Text {
                                face: Face::Display,
                                size: block.size() * 1.25,
                                x: area.x,
                                y: first_line,
                                anchor: Anchor::Left,
                                text: rank.to_string(),
                            },
                        });
                    }
                    false => {
                        let radius = block.size() * 0.22;
                        self.pieces.push(Piece {
                            element,
                            slide,
                            colour: accent,
                            shape: Shape::Dot {
                                x: area.x + radius,
                                y: first_line - block.size() * 0.33,
                                radius,
                            },
                        });
                    }
                }
                self.place(
                    block,
                    (area.x + column, top, Anchor::Left),
                    element,
                    slide,
                    ink,
                );
                top += self.height(block) + gap;
            }
            return;
        }
    }

    /// The texts of a character's scene, where the figure leaves room:
    /// above its head in a tall frame, on its free side in a wide one. The
    /// title, the lines and the footnote are one stack, sized down
    /// together until it holds. Over a picture, and always in a square
    /// frame, where an arm may pass behind them, each lies on a panel of
    /// the ground's colour that enters with it.
    fn beside_character(&mut self, composition: &Composition, character: &PosedCharacter) {
        let place = Place::of(self.shape);
        let area = place.texts(self.room, character.stand);
        let panels = character.backdrop.is_some() || self.shape == FrameShape::Square;
        let (pad_x, pad_y) = match panels {
            true => (self.u(24.0), self.u(16.0)),
            false => (0.0, 0.0),
        };
        let width = area.width - 2.0 * pad_x;
        let (title_rule, footnote_rule) = match self.shape {
            FrameShape::Square => (rules::TITLE_NARROW, rules::FOOTNOTE_NARROW),
            _ => (rules::TITLE, rules::FOOTNOTE),
        };
        let mut scale = 1.0;
        let before = self.misfits.len();
        // Each text with where it starts, its element and whether it is a
        // line, which has a dot before it.
        let (stack, gap, total) = loop {
            let mut stack: Vec<(Block, Option<usize>, bool)> = Vec::new();
            if let Some(title) = &composition.title {
                let block = self.fit_scaled(Face::Display, title, title_rule, scale, width);
                stack.push((block, Some(0), false));
            }
            let first = stack.len();
            let column = self.u(DOT_COLUMN) * scale;
            for (index, line) in character.lines.iter().enumerate() {
                let block = self.fit_scaled(
                    Face::Text,
                    &line.text,
                    rules::LIST_LINE,
                    scale,
                    width - column,
                );
                stack.push((block, Some(first + index), true));
            }
            if let Some(footnote) = &composition.footnote {
                let block = self.fit_scaled(Face::Text, footnote, footnote_rule, scale, width);
                stack.push((block, None, false));
            }
            let gap = self.u(if panels { 14.0 } else { 26.0 }) * scale;
            let total = stack
                .iter()
                .map(|(block, ..)| self.height(block) + 2.0 * pad_y * scale + gap)
                .sum::<f32>()
                - gap;
            if total > area.height && scale > 0.3 {
                scale *= (area.height / total).max(0.5) * 0.98;
                self.misfits.truncate(before);
                continue;
            }
            self.overflow |= total > area.height + 0.5;
            break (stack, gap, total);
        };
        let (pad_y, column) = (pad_y * scale, self.u(DOT_COLUMN) * scale);
        let mut top = area.y + ((area.height - total) / 2.0).max(0.0);
        let (ink, muted, accent, ground) = (self.ink, self.muted, self.accent, self.ground);
        let rise = self.rise();
        for (block, element, line) in &stack {
            let height = self.height(block) + 2.0 * pad_y;
            let slide = match (element, line) {
                (None, _) => Slide::Still,
                (_, true) => Slide::Right(self.u(48.0)),
                (_, false) => rise,
            };
            let x = area.x + pad_x;
            if panels {
                let across = self.block_width(block) + if *line { column } else { 0.0 };
                self.pieces.push(Piece {
                    element: *element,
                    slide,
                    colour: ground,
                    shape: Shape::Rect {
                        area: Area {
                            x: area.x,
                            y: top,
                            width: (across + 2.0 * pad_x).min(area.width),
                            height,
                        },
                        radius: self.radius(self.u(72.0)).min(height / 2.0),
                    },
                });
            }
            let text_top = top + pad_y;
            if *line {
                let radius = block.size() * 0.22;
                self.pieces.push(Piece {
                    element: *element,
                    slide,
                    colour: accent,
                    shape: Shape::Dot {
                        x: x + radius,
                        y: self.baseline(block, text_top) - block.size() * 0.33,
                        radius,
                    },
                });
            }
            let left = if *line { x + column } else { x };
            let colour = if element.is_none() { muted } else { ink };
            self.place(
                block,
                (left, text_top, Anchor::Left),
                *element,
                slide,
                colour,
            );
            top += height + gap;
        }
    }

    /// Events down a line at the left, each its *when* over its text.
    fn timeline_tall(&mut self, events: &[(&str, &str)], first: usize, area: Area) {
        let dot = self.u(14.0);
        let line_x = area.x + dot;
        let text_x = line_x + dot + self.u(30.0);
        let width = area.right() - text_x;
        let count = events.len();
        let mut scale = 1.0;
        let before = self.misfits.len();
        loop {
            let blocks: Vec<(Block, Block)> = events
                .iter()
                .map(|(when, text)| {
                    (
                        self.fit_scaled(Face::Display, when, rules::WHEN, scale, width),
                        self.fit_scaled(Face::Text, text, rules::EVENT, scale, width),
                    )
                })
                .collect();
            let (inner, gap) = (self.u(6.0) * scale, self.u(26.0) * scale);
            let heights: Vec<f32> = blocks
                .iter()
                .map(|(when, text)| self.height(when) + inner + self.height(text))
                .collect();
            let total = heights.iter().sum::<f32>() + gap * (count as f32 - 1.0);
            if total > area.height && scale > 0.3 {
                scale *= (area.height / total).max(0.5) * 0.98;
                self.misfits.truncate(before);
                continue;
            }
            self.overflow |= total > area.height + 0.5;
            let mut top = area.y + ((area.height - total) / 2.0).max(0.0);
            let mut stops = Vec::new();
            let mut tops = Vec::new();
            for ((when, _), height) in blocks.iter().zip(&heights) {
                stops.push((line_x, self.baseline(when, top) - when.size() * 0.36));
                tops.push(top);
                top += height + gap;
            }
            self.timeline_line(&stops, first);
            let (ink, accent, rise) = (self.ink, self.accent, self.rise());
            for (index, ((when, text), top)) in blocks.iter().zip(tops).enumerate() {
                let element = Some(first + index);
                self.pieces.push(Piece {
                    element,
                    slide: Slide::Still,
                    colour: accent,
                    shape: Shape::Dot {
                        x: stops[index].0,
                        y: stops[index].1,
                        radius: dot,
                    },
                });
                self.place(when, (text_x, top, Anchor::Left), element, rise, accent);
                let below = top + self.height(when) + inner;
                self.place(text, (text_x, below, Anchor::Left), element, rise, ink);
            }
            return;
        }
    }

    /// Events along a line across the room, their texts above and below
    /// it in turn so long ones never meet.
    fn timeline_wide(&mut self, events: &[(&str, &str)], first: usize, area: Area) {
        let dot = self.u(14.0);
        let count = events.len();
        let slot = area.width / count as f32;
        // The events above the line share the room's width evenly, and so
        // do those below: each box is its share, so no two boxes on a side
        // ever meet. Its text is centred on its dot as far as the box
        // allows.
        let boxes: Vec<(f32, f32)> = (0..count)
            .map(|index| {
                let side = count.div_ceil(2) - (index % 2) * (count % 2);
                let share = area.width / side.max(1) as f32;
                let left = area.x + share * (index / 2) as f32;
                (left, share)
            })
            .collect();
        let mut scale = 1.0;
        let before = self.misfits.len();
        loop {
            let blocks: Vec<(Block, Block)> = events
                .iter()
                .zip(&boxes)
                .map(|((when, text), &(_, share))| {
                    let width = share * 0.94;
                    (
                        self.fit_scaled(Face::Display, when, rules::WHEN, scale, width),
                        self.fit_scaled(Face::Text, text, rules::EVENT_WIDE, scale, width),
                    )
                })
                .collect();
            let inner = self.u(6.0) * scale;
            let gap = self.u(20.0) * scale;
            let height = |builder: &Self, (when, text): &(Block, Block)| {
                builder.height(when) + inner + builder.height(text)
            };
            let above = blocks
                .iter()
                .step_by(2)
                .map(|block| height(self, block))
                .fold(0.0, f32::max);
            let below = blocks
                .iter()
                .skip(1)
                .step_by(2)
                .map(|block| height(self, block))
                .fold(0.0, f32::max);
            let total = above + below + 2.0 * (gap + dot);
            if total > area.height && scale > 0.3 {
                scale *= (area.height / total).max(0.5) * 0.98;
                self.misfits.truncate(before);
                continue;
            }
            self.overflow |= total > area.height + 0.5;
            let line_y = area.y + ((area.height - total) / 2.0).max(0.0) + above + gap + dot;
            let stops: Vec<(f32, f32)> = (0..count)
                .map(|index| (area.x + slot * (index as f32 + 0.5), line_y))
                .collect();
            self.timeline_line(&stops, first);
            let (ink, accent, rise) = (self.ink, self.accent, self.rise());
            for (index, block) in blocks.iter().enumerate() {
                let element = Some(first + index);
                let (when, text) = block;
                self.pieces.push(Piece {
                    element,
                    slide: Slide::Still,
                    colour: accent,
                    shape: Shape::Dot {
                        x: stops[index].0,
                        y: line_y,
                        radius: dot,
                    },
                });
                let (left, share) = boxes[index];
                let half = self.block_width(when).max(self.block_width(text)) / 2.0;
                let centre = match half * 2.0 < share {
                    true => stops[index].0.clamp(left + half, left + share - half),
                    false => left + share / 2.0,
                };
                let top = match index % 2 {
                    0 => line_y - dot - gap - height(self, block),
                    _ => line_y + dot + gap,
                };
                self.place(when, (centre, top, Anchor::Centre), element, rise, accent);
                let lower = top + self.height(when) + inner;
                self.place(text, (centre, lower, Anchor::Centre), element, rise, ink);
            }
            return;
        }
    }

    /// The faint line under a timeline, from the first frame, and the line
    /// that draws itself to each stop as its event enters.
    fn timeline_line(&mut self, stops: &[(f32, f32)], first: usize) {
        let (Some(start), Some(end)) = (stops.first(), stops.last()) else {
            return;
        };
        let thickness = self.line(6.0);
        let half = thickness / 2.0;
        let muted = self.muted;
        self.pieces.push(Piece {
            element: None,
            slide: Slide::Still,
            colour: muted.faded(0.3),
            shape: Shape::Rect {
                area: Area {
                    x: start.0 - half,
                    y: start.1 - half,
                    width: end.0 - start.0 + thickness,
                    height: end.1 - start.1 + thickness,
                },
                radius: half,
            },
        });
        self.pieces.push(Piece {
            element: None,
            slide: Slide::Still,
            colour: muted,
            shape: Shape::Reach {
                from: *start,
                stops: stops.to_vec(),
                elements: (first..first + stops.len()).collect(),
                thickness,
            },
        });
    }

    /// The quotation in typographic quotes under a large mark, then who
    /// said it and who they were.
    fn quote(&mut self, text: &str, by: &str, role: Option<&str>, area: Area) {
        let quoted = format!("“{text}”");
        let mut scale = 1.0;
        let before = self.misfits.len();
        let (block, by, role, mark, mark_height, height) = loop {
            let block = self.fit_scaled(Face::Text, &quoted, rules::QUOTE, scale, area.width);
            let by = self.fit_scaled(Face::Text, &format!("— {by}"), rules::BY, scale, area.width);
            let role =
                role.map(|role| self.fit_scaled(Face::Text, role, rules::ROLE, scale, area.width));
            let mark = self.u(150.0) * scale;
            let mark_height = mark * 0.5;
            let mut height = mark_height + self.height(&block) + self.u(32.0) + self.height(&by);
            if let Some(role) = &role {
                height += self.u(6.0) + self.height(role);
            }
            if height > area.height && scale > 0.3 {
                scale *= (area.height / height).max(0.5) * 0.98;
                self.misfits.truncate(before);
                continue;
            }
            self.overflow |= height > area.height + 0.5;
            break (block, by, role, mark, mark_height, height);
        };
        let mut top = area.y + ((area.height - height) / 2.0).max(0.0);
        let (ink, muted, accent, rise) = (self.ink, self.muted, self.accent, self.rise());
        self.pieces.push(Piece {
            element: Some(0),
            slide: rise,
            colour: accent,
            shape: Shape::Text {
                face: Face::Display,
                size: mark,
                x: area.x,
                y: top + mark * 0.78,
                anchor: Anchor::Left,
                text: "“".to_owned(),
            },
        });
        top += mark_height;
        self.place(&block, (area.x, top, Anchor::Left), Some(0), rise, ink);
        top += self.height(&block) + self.u(32.0);
        self.place(&by, (area.x, top, Anchor::Left), Some(1), rise, accent);
        top += self.height(&by) + self.u(6.0);
        if let Some(role) = &role {
            self.place(role, (area.x, top, Anchor::Left), Some(1), rise, muted);
        }
    }
}

/// A decimal as a float, for a bar's length only: never shown.
fn as_float(value: &Decimal) -> f64 {
    value.as_str().parse().unwrap_or(0.0)
}

#[cfg(test)]
mod tests;
