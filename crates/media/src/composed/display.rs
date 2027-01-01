//! The display list a design gives for one frame: what to draw, in
//! pixels of the frame, y down. The renderer only fills it.

use bardo_domain::Rgb;

use super::text::Face;

/// A colour with its opacity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub fn of(colour: Rgb) -> Rgba {
        Rgba(colour.0, colour.1, colour.2, 255)
    }

    /// The colour with its opacity times `alpha` (0 to 1).
    pub fn faded(self, alpha: f32) -> Rgba {
        let alpha = (f32::from(self.3) * alpha.clamp(0.0, 1.0)).round() as u8;
        Rgba(self.0, self.1, self.2, alpha)
    }
}

/// A box in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Area {
    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    pub fn centre_x(&self) -> f32 {
        self.x + self.width / 2.0
    }

    /// Whether `other` lies within this box (a pixel's slack for rounding).
    pub fn holds(&self, other: &Area) -> bool {
        other.x >= self.x - 0.5
            && other.y >= self.y - 0.5
            && other.right() <= self.right() + 0.5
            && other.bottom() <= self.bottom() + 0.5
    }
}

/// Where a text's `x` is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Left,
    Centre,
    Right,
}

/// One thing to draw.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// The whole frame, in a colour or a vertical gradient.
    Ground { top: Rgba, bottom: Rgba },
    /// A rectangle with rounded corners (`radius` 0: square).
    Rect {
        area: Area,
        radius: f32,
        colour: Rgba,
    },
    /// One of the layout's pictures, with its top left corner here: the
    /// only thing beside the ground that may lie outside the room.
    Picture { picture: usize, x: i32, y: i32 },
    Circle {
        x: f32,
        y: f32,
        radius: f32,
        colour: Rgba,
    },
    /// A straight line with round ends.
    Line {
        from: (f32, f32),
        to: (f32, f32),
        width: f32,
        colour: Rgba,
    },
    /// One line of text; `y` is its baseline.
    Text {
        face: Face,
        size: f32,
        x: f32,
        y: f32,
        anchor: Anchor,
        text: String,
        colour: Rgba,
    },
}
