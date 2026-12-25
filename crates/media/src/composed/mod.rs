//! Composed scenes drawn into clips (#503, docs/spec/composed-scenes.md,
//! ADR-0057): each design laid out in the composed room of the frame's
//! shape ([`design`]), a posed character's pictures ([`figure`]), a display list for any time, filled by tiny-skia
//! with text shaped by harfrust ([`raster`]), and the frames piped to the
//! sidecar ([`clip`]). Nothing here reaches a model, and no text reaches
//! ffmpeg: only pixels do.

pub mod clip;
pub mod design;
pub mod display;
pub mod figure;
pub mod raster;
pub mod text;

pub use clip::{ComposeError, MAX_THREADS, draw_clip, frame_count, frame_time};
pub use design::{ComposedScene, Layout, composed_room, counted};
pub use display::{Anchor, Area, Op, Rgba};
pub use figure::{BadPicture, Figure};
pub use raster::{RenderError, Renderer};
pub use text::{BadFont, Face, FitRule, Shaper};
