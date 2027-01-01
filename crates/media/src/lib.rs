//! Media files: MP3 frames (duration, joining parts), the format and
//! length of audio the user brings, and audio playback, without ffmpeg;
//! probing, frames, waveforms, proxies, preview and render through the
//! bundled ffmpeg (ADR-0007); the control videos' frames drawn on the
//! processor (`control`); product shots composed from a product's own
//! image, on the processor too (`product_shot`); composed scenes drawn
//! into clips (`composed`); a pose sheet's pictures measured, and the
//! mouth found in each edit (`pose`); custom scenes' pages filmed in a
//! browser on the computer (`filmer`); 3D scenes drawn by the user's own
//! Blender behind a wall (`blender`); motion guides drawn and encoded
//! (`motion_guide`), the C++ engine among their renderers as a sidecar
//! (`cpp_guide`); what Bardo makes of a 3D scene itself, its ground, its
//! model's file and its names (`three_d`).

pub mod audio;
pub mod blender;
pub mod composed;
pub mod control;
pub mod cpp_guide;
mod engine;
pub mod ffmpeg;
pub mod filmer;
mod fingerprint;
mod miniature;
pub mod motion_guide;
pub mod mp3;
mod pcm;
mod playback;
pub mod pose;
mod product_shot;
mod still_depth;
pub mod three_d;
pub mod voice;

pub use audio::{AudioFormat, AudioInfo, ProbeError};
pub use engine::{BundledFfmpeg, MediaEngine};
pub use fingerprint::{Fingerprint, fingerprint};
pub use miniature::{MINIATURE_BOX, MiniatureError, bounded_jpeg, miniature};
pub use pcm::{Chunk, PcmStream};
pub use playback::{
    AudioOutput, DeviceAudio, PcmClock, PcmSource, Playback, PlaybackError, StreamPlayback,
};
pub use product_shot::ProductShots;
pub use still_depth::{depth_png, frame_png, whole_still};
