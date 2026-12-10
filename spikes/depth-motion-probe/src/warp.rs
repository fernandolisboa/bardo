//! The motion and its parallax, in the coordinates of the framed picture
//! drawn twice the output's size (the "large" picture Bardo takes its view
//! from, ADR-0019).
//!
//! The view is Bardo's own: `bardo_domain::Motion::view_at`, a window of
//! the frame's shape `zoom` times smaller than the large picture. The
//! parallax moves what is far a little less than what is near: the nearest
//! point follows the view exactly, as every point does today, and the
//! farthest lags by up to `parallax` of half the window's width by the end
//! of the move. Both methods draw the same motion: `displace` looks up
//! where each point of the picture comes from (backward, with the depth
//! where it lands), the mesh moves each corner of a grid to where it goes
//! (forward, with the depth where it starts).

use bardo_domain::{Motion, MotionKind, MotionView};

/// Width and height of the large picture.
#[derive(Debug, Clone, Copy)]
pub struct Large {
    pub width: f64,
    pub height: f64,
}

/// One frame's view: the window's top-left corner and size in the large
/// picture.
#[derive(Debug, Clone, Copy)]
pub struct Window {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Window {
    /// The window `view` takes from `large`, as `zoompan` places it.
    pub fn of(view: MotionView, large: Large) -> Window {
        let width = large.width / view.zoom;
        let height = large.height / view.zoom;
        Window {
            x: (large.width - width) * view.x,
            y: (large.height - height) * view.y,
            width,
            height,
        }
    }

    pub fn centre(&self) -> (f64, f64) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }
}

/// The parallax of `motion`: how it pushes a point of depth `near` (0 far,
/// 1 near) away from where the view alone puts it.
#[derive(Debug, Clone, Copy)]
pub struct Parallax {
    pub motion: Motion,
    /// The lag of the farthest point at the end, in half the window's size
    /// along the move (its width for a zoom or a pan across).
    pub amount: f64,
}

impl Parallax {
    /// How far the lag has grown `progress` of the way through: the share
    /// of the move done so far.
    fn grown(&self, progress: f64) -> f64 {
        progress.clamp(0.0, 1.0)
    }

    /// The offset `displace` reads: a point `q` of the moved picture shows
    /// the large picture at `q + offset`, with `near` the depth at `q`.
    /// Full strength (the end of the move); the filter graph fades it in.
    pub fn backward(&self, q: (f64, f64), near: f64, large: Large) -> (f64, f64) {
        let lag = self.amount * (1.0 - near);
        let end = Window::of(self.motion.view_at(1.0), large);
        match self.motion.kind {
            // Far points take their picture from farther out (zoom in) or
            // nearer in (zoom out) than the view alone: they grow less.
            MotionKind::ZoomIn | MotionKind::ZoomOut => {
                let sign = if self.motion.kind == MotionKind::ZoomIn {
                    1.0
                } else {
                    -1.0
                };
                // The zoom's centre does not move.
                let (cx, cy) = end.centre();
                (sign * lag * (q.0 - cx), sign * lag * (q.1 - cy))
            }
            // Far points travel less with the view: they show what lies
            // back along its way.
            kind => {
                let (ux, uy) = direction(kind);
                let back = 0.5 * lag * along(kind, end);
                (-ux * back, -uy * back)
            }
        }
    }

    /// Where the mesh puts a point `p` of the large picture `progress` of
    /// the way through, with `near` its depth: the place in the large
    /// picture the view then shows it at (the inverse of `backward`).
    pub fn forward(&self, p: (f64, f64), near: f64, progress: f64, large: Large) -> (f64, f64) {
        let lag = self.amount * (1.0 - near) * self.grown(progress);
        let window = Window::of(self.motion.view_at(progress), large);
        match self.motion.kind {
            MotionKind::ZoomIn | MotionKind::ZoomOut => {
                let sign = if self.motion.kind == MotionKind::ZoomIn {
                    1.0
                } else {
                    -1.0
                };
                let (cx, cy) = window.centre();
                let scale = 1.0 / (1.0 + sign * lag);
                (cx + (p.0 - cx) * scale, cy + (p.1 - cy) * scale)
            }
            kind => {
                let (ux, uy) = direction(kind);
                let back = 0.5 * lag * along(kind, window);
                (p.0 + ux * back, p.1 + uy * back)
            }
        }
    }
}

/// The window's size along a pan's way: its width for a pan across, its
/// height for a pan up or down, so the lag is the same share of the
/// travel either way.
fn along(kind: MotionKind, window: Window) -> f64 {
    match kind {
        MotionKind::PanUp | MotionKind::PanDown => window.height,
        _ => window.width,
    }
}

/// Which way the view travels in a pan, in the picture's axes.
fn direction(kind: MotionKind) -> (f64, f64) {
    match kind {
        MotionKind::PanLeft => (-1.0, 0.0),
        MotionKind::PanRight => (1.0, 0.0),
        MotionKind::PanUp => (0.0, -1.0),
        MotionKind::PanDown => (0.0, 1.0),
        MotionKind::ZoomIn | MotionKind::ZoomOut => (0.0, 0.0),
    }
}

/// A point of the large picture to the output's pixels, through `window`.
pub fn to_output(p: (f64, f64), window: Window, out: (u32, u32)) -> (f64, f64) {
    (
        (p.0 - window.x) * f64::from(out.0) / window.width,
        (p.1 - window.y) * f64::from(out.1) / window.height,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use bardo_domain::MotionStrength;

    const LARGE: Large = Large {
        width: 3840.0,
        height: 2160.0,
    };

    fn parallax(kind: MotionKind) -> Parallax {
        Parallax {
            motion: Motion::new(kind, MotionStrength::Medium),
            amount: 0.06,
        }
    }

    #[test]
    fn the_nearest_point_follows_the_view_alone() {
        for kind in MotionKind::ALL {
            let p = parallax(kind);
            assert_eq!(p.backward((100.0, 900.0), 1.0, LARGE), (0.0, 0.0));
            assert_eq!(p.forward((100.0, 900.0), 1.0, 0.7, LARGE), (100.0, 900.0));
        }
    }

    #[test]
    fn nothing_moves_apart_at_the_start() {
        for kind in MotionKind::ALL {
            assert_eq!(
                parallax(kind).forward((100.0, 900.0), 0.0, 0.0, LARGE),
                (100.0, 900.0)
            );
        }
    }

    #[test]
    fn forward_undoes_backward_at_the_end_for_a_flat_picture() {
        for kind in MotionKind::ALL {
            let p = parallax(kind);
            let q = (1234.0, 567.0);
            let (dx, dy) = p.backward(q, 0.0, LARGE);
            let source = (q.0 + dx, q.1 + dy);
            let back = p.forward(source, 0.0, 1.0, LARGE);
            assert!(
                (back.0 - q.0).abs() < 1e-6 && (back.1 - q.1).abs() < 1e-6,
                "{kind:?}: {back:?} for {q:?}"
            );
        }
    }

    #[test]
    fn far_points_grow_less_in_a_zoom_in() {
        let p = parallax(MotionKind::ZoomIn);
        let window = Window::of(p.motion.view_at(1.0), LARGE);
        let corner = (window.x + 10.0, window.y + 10.0);
        let far = to_output(p.forward(corner, 0.0, 1.0, LARGE), window, (1920, 1080));
        let near = to_output(p.forward(corner, 1.0, 1.0, LARGE), window, (1920, 1080));
        // The far corner is drawn nearer the middle than the near one.
        assert!(far.0 > near.0 && far.1 > near.1, "{far:?} {near:?}");
    }

    #[test]
    fn the_largest_offset_fits_displaces_range_at_medium_strength() {
        for kind in MotionKind::ALL {
            let p = parallax(kind);
            for q in [(0.0, 0.0), (3840.0, 2160.0), (0.0, 2160.0)] {
                let (dx, dy) = p.backward(q, 0.0, LARGE);
                assert!(dx.abs() <= 127.0 && dy.abs() <= 127.0, "{kind:?} {dx} {dy}");
            }
        }
    }
}
