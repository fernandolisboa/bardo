//! What the editor and the render ask of ffmpeg, behind a trait so the app
//! can be tested without it, and the bundled build found on first use.

use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use crate::PcmStream;
use crate::voice::VoiceSound;
use bardo_domain::RgbFrame;

use crate::ffmpeg::{
    ControlOutput, Encoders, Ffmpeg, FileTags, FrameSink, FrameSize, FrameSource, FrameStream,
    GrayDepth, GraySink, GraySource, Loudness, LoudnessTarget, MediaError, MediaInfo, Monitor,
    Output, PieceCut, ProxySettings, RenderPlan, ThumbnailSpec, VideoEncoder, VideoPart, VoiceCut,
    Waveform,
};

/// The media work the editor and the render need: probing, proxies,
/// waveforms, preview, loudness and the final render.
pub trait MediaEngine: Send + Sync {
    /// What a media file holds: its length and streams. Fails on a file
    /// that is not media ffmpeg reads.
    fn probe(&self, path: &Path) -> Result<MediaInfo, MediaError>;

    /// [`Self::probe`], with what the file's own tags say (#705).
    fn probe_tagged(&self, path: &Path) -> Result<(MediaInfo, FileTags), MediaError>;

    /// What a file downloaded from a media bank holds, read through the
    /// `file` protocol alone with `demuxer` forced (docs/spec/dossier.md
    /// *The fetcher*).
    fn probe_downloaded(&self, path: &Path, demuxer: &str) -> Result<MediaInfo, MediaError>;

    /// A 540-line proxy of a video file (ADR-0007).
    fn build_proxy(
        &self,
        source: &Path,
        destination: &Path,
        monitor: &dyn Monitor,
    ) -> Result<(), MediaError>;

    /// A 540-line JPEG of an image file.
    fn build_still_proxy(&self, source: &Path, destination: &Path) -> Result<(), MediaError>;

    /// Peaks of an audio file's first stream.
    fn waveform(&self, path: &Path, peaks_per_second: u32) -> Result<Waveform, MediaError>;

    /// How loud the voice in an audio file is, `per_second` levels of it
    /// from 0 to 1 against the loud end of the whole file (#825).
    fn speech_levels(&self, path: &Path, per_second: u32) -> Result<Vec<f32>, MediaError>;

    /// Frames of `plan` from `from` on, as they decode.
    fn preview(
        &self,
        plan: &RenderPlan,
        from: Duration,
        size: FrameSize,
        fps: (u32, u32),
    ) -> Result<FrameStream, MediaError>;

    /// The audio mix of `plan` from `from` on, as it decodes.
    fn preview_audio(&self, plan: &RenderPlan, from: Duration) -> Result<PcmStream, MediaError>;

    /// The video encoders that work on this machine. Tried once, then
    /// remembered.
    fn encoders(&self) -> Result<Encoders, MediaError>;

    /// The loudness of `plan`'s mix before normalization.
    fn measure_mix(&self, plan: &RenderPlan, monitor: &dyn Monitor)
    -> Result<Loudness, MediaError>;

    /// Renders `plan` to the MP4 at `destination`, normalized to
    /// `loudness` when given.
    fn render(
        &self,
        plan: &RenderPlan,
        output: &Output,
        loudness: Option<LoudnessTarget>,
        destination: &Path,
        monitor: &dyn Monitor,
    ) -> Result<(), MediaError>;

    /// The loudness of a file's sound.
    fn measure_loudness(&self, path: &Path, monitor: &dyn Monitor) -> Result<Loudness, MediaError>;

    /// Composes a YouTube thumbnail into the JPEG at `destination`.
    fn compose_thumbnail(&self, spec: &ThumbnailSpec, destination: &Path)
    -> Result<(), MediaError>;

    /// Sets an end card's `text` (#281) on the picture at `picture`, in
    /// `layout`'s text box, into the PNG at `destination`.
    fn draw_card_text(
        &self,
        picture: &Path,
        layout: &bardo_domain::CardLayout,
        text: &bardo_domain::CardText,
        destination: &Path,
    ) -> Result<(), MediaError>;

    /// Rewrites the picture at `source` as a JPEG of the same size at
    /// `destination`, within `max_bytes`.
    fn fit_picture(
        &self,
        source: &Path,
        destination: &Path,
        max_bytes: u64,
    ) -> Result<(), MediaError>;

    /// Writes the picture at `source` as a PNG at `destination`, at most
    /// `side` pixels on its longer side, what is see-through in it kept.
    fn small_png(&self, source: &Path, side: u32, destination: &Path) -> Result<(), MediaError>;

    /// Writes the frame of the video at `source` shown at `at` as a JPEG
    /// at `destination`, within `max_bytes` (#192).
    fn frame_picture(
        &self,
        source: &Path,
        at: Duration,
        destination: &Path,
        max_bytes: u64,
    ) -> Result<(), MediaError>;

    /// Writes a small still of a reference video's frame board (#389): the
    /// frame of the video at `source` shown at `at`, at most `lines` high,
    /// as a JPEG at `destination` within `max_bytes`.
    fn board_still(
        &self,
        source: &Path,
        at: Duration,
        lines: u32,
        destination: &Path,
        max_bytes: u64,
    ) -> Result<(), MediaError>;

    /// Writes one end of an AI bridge (#363) as a JPEG at `destination`,
    /// within `max_bytes`: a video's frame at `at`, or a still with none,
    /// covering `size` when given (`Ffmpeg::bridge_frame`).
    fn bridge_frame(
        &self,
        source: &Path,
        at: Option<Duration>,
        size: Option<(u32, u32)>,
        destination: &Path,
        max_bytes: u64,
    ) -> Result<(), MediaError>;

    /// Writes the sound of the recording at `source` to `destination` as
    /// mono 16-bit WAV at 44.1 kHz.
    fn extract_sound(
        &self,
        source: &Path,
        destination: &Path,
        monitor: &dyn Monitor,
    ) -> Result<(), MediaError>;

    /// Encodes speech a voice read as WAV (#575) at `source` into the MP3
    /// narration is kept in, at `destination`.
    fn encode_speech(&self, source: &Path, destination: &Path) -> Result<(), MediaError>;

    /// The frames of the recording at `path` (`size` its picture) from
    /// `from` for `length`, at a steady `fps_milli` thousandths a second,
    /// as RGB no larger than 1080p (#190).
    fn rgb_frames(
        &self,
        path: &Path,
        from: Duration,
        length: Duration,
        fps_milli: u32,
        size: (u32, u32),
    ) -> Result<Box<dyn FrameSource>, MediaError>;

    /// Writes gray frames of `size` losslessly to `destination` (FFV1 in
    /// Matroska); the file is there once the sink finishes.
    fn gray_writer(
        &self,
        destination: &Path,
        size: (u32, u32),
        fps_milli: u32,
        depth: GrayDepth,
    ) -> Result<Box<dyn GraySink>, MediaError>;

    /// The gray frames of a file `gray_writer` wrote.
    fn gray_frames(
        &self,
        path: &Path,
        size: (u32, u32),
        depth: GrayDepth,
    ) -> Result<Box<dyn GraySource>, MediaError>;

    /// The frames of the recording at `path` from `from` for `length`, at
    /// a steady `fps_milli` thousandths a second, as RGB at `size` (#191).
    fn video_frames(
        &self,
        path: &Path,
        from: Duration,
        length: Duration,
        fps_milli: u32,
        size: (u32, u32),
    ) -> Result<Box<dyn FrameSource>, MediaError>;

    /// Starts a control video at `destination` from RGBA frames, with
    /// `voice` as its sound; the file is there once the sink finishes.
    fn control_writer(
        &self,
        destination: &Path,
        output: &ControlOutput,
        voice: &VoiceCut,
    ) -> Result<Box<dyn FrameSink>, MediaError>;

    /// Starts a composed scene's clip at `destination` (#503) from RGBA
    /// frames of `size`, encoded by `encoder`, tagged BT.709; the file is
    /// there once the sink finishes.
    fn composed_writer(
        &self,
        destination: &Path,
        size: (u32, u32),
        encoder: VideoEncoder,
    ) -> Result<Box<dyn FrameSink>, MediaError>;

    /// Starts a filmed clip at `destination` (#741) from whole JPEG
    /// pictures of one size, encoded and tagged as a composed clip; the
    /// file is there once the sink finishes.
    fn filmed_writer(
        &self,
        destination: &Path,
        encoder: VideoEncoder,
    ) -> Result<Box<dyn FrameSink>, MediaError>;

    /// Starts a motion guide's silent MP4 at `destination` (#622) from RGB
    /// frames of `size` at `fps`, encoded by `encoder`; the file is there
    /// once the sink finishes.
    fn guide_writer(
        &self,
        destination: &Path,
        size: (u32, u32),
        fps: u32,
        encoder: VideoEncoder,
    ) -> Result<Box<dyn FrameSink>, MediaError>;

    /// Starts the silent MP4 of what Blender drew at `destination` (#735)
    /// from RGB frames of `size`, encoded by `encoder` finely enough to
    /// write names over it later; the file is there once the sink finishes.
    fn plate_writer(
        &self,
        destination: &Path,
        size: (u32, u32),
        encoder: VideoEncoder,
    ) -> Result<Box<dyn FrameSink>, MediaError>;

    /// Joins stretches of videos, in order, into one silent MP4 at
    /// `destination` of `size` at `fps`, encoded by `encoder` (#645): a
    /// scene's clip with one shot replaced, or one shot of a motion guide.
    fn join_video(
        &self,
        parts: &[VideoPart],
        size: (u32, u32),
        fps: u32,
        encoder: VideoEncoder,
        destination: &Path,
        monitor: &dyn Monitor,
    ) -> Result<(), MediaError>;

    /// A Recording-mode control video: the stretch of `source` the voice
    /// covers, scaled, with the voice for its sound.
    fn cut_recording(
        &self,
        source: &Path,
        output: &ControlOutput,
        voice: &VoiceCut,
        destination: &Path,
        monitor: &dyn Monitor,
    ) -> Result<(), MediaError>;

    /// The picture at `path` scaled to cover `size` and centred, as RGB.
    fn cover_picture(&self, path: &Path, size: (u32, u32)) -> Result<RgbFrame, MediaError>;

    /// The still at `path`, whole, no larger than its depth is read at
    /// (#480).
    fn whole_still(&self, path: &Path) -> Result<RgbFrame, MediaError>;

    /// The analysis copy of `length` of `source` from `start` (360 lines,
    /// two frames a second, one channel of sound, MP4), and when the
    /// picture changes shot, counted from the excerpt's start.
    fn analysis_copy(
        &self,
        source: &Path,
        start: Duration,
        length: Duration,
        destination: &Path,
        monitor: &dyn Monitor,
    ) -> Result<Vec<Duration>, MediaError>;

    /// Loudness of the sound of `length` of `source` from `start`; `None`
    /// for a source with no sound.
    fn excerpt_loudness(
        &self,
        source: &Path,
        start: Duration,
        length: Duration,
        monitor: &dyn Monitor,
    ) -> Result<Option<Loudness>, MediaError>;

    /// Writes the sound of `length` of `source` from `start` to
    /// `destination` as a small mono MP3 (#706).
    fn sound_part(
        &self,
        source: &Path,
        start: Duration,
        length: Duration,
        destination: &Path,
        monitor: &dyn Monitor,
    ) -> Result<(), MediaError>;

    /// The middle of the longest pause in the `window` before `mark` of
    /// `source`'s sound (#706).
    fn pause_before(
        &self,
        source: &Path,
        mark: Duration,
        window: Duration,
    ) -> Result<Duration, MediaError>;

    /// Cuts the `stretch` (start and length) of `source` into a
    /// highlight's piece (#708): its picture at `picture`, copied where it
    /// can be and encoded by `encoder` where not, and its sound at
    /// `sound`, both starting at the moment the answer says.
    fn cut_piece(
        &self,
        source: &Path,
        stretch: (Duration, Duration),
        encoder: VideoEncoder,
        picture: &Path,
        sound: &Path,
        monitor: &dyn Monitor,
    ) -> Result<PieceCut, MediaError>;

    /// The sound of the file at `path`, whole, at the rate voices are kept
    /// at and in one or two channels (#714).
    fn read_voice(&self, path: &Path) -> Result<VoiceSound, MediaError>;

    /// Keeps `sound` at `destination` as a highlight's voice file.
    fn write_voice(&self, sound: &VoiceSound, destination: &Path) -> Result<(), MediaError>;

    /// When the picture of `length` of `source` from `start` changes shot,
    /// counted from the start of the file (#706). `notes` is a file to
    /// write to meanwhile.
    fn shot_changes(
        &self,
        source: &Path,
        start: Duration,
        length: Duration,
        notes: &Path,
        monitor: &dyn Monitor,
    ) -> Result<Vec<Duration>, MediaError>;
}

/// The bundled ffmpeg, located the first time it is needed. A failed
/// lookup is tried again next time (the user may install it meanwhile).
#[derive(Debug, Default)]
pub struct BundledFfmpeg {
    found: OnceLock<Ffmpeg>,
    encoders: OnceLock<Encoders>,
}

impl BundledFfmpeg {
    pub fn new() -> BundledFfmpeg {
        BundledFfmpeg::default()
    }

    fn ffmpeg(&self) -> Result<&Ffmpeg, MediaError> {
        if let Some(found) = self.found.get() {
            return Ok(found);
        }
        let located = Ffmpeg::locate()?;
        Ok(self.found.get_or_init(|| located))
    }
}

impl MediaEngine for BundledFfmpeg {
    fn probe(&self, path: &Path) -> Result<MediaInfo, MediaError> {
        self.ffmpeg()?.probe(path)
    }

    fn probe_tagged(&self, path: &Path) -> Result<(MediaInfo, FileTags), MediaError> {
        self.ffmpeg()?.probe_tagged(path)
    }

    fn probe_downloaded(&self, path: &Path, demuxer: &str) -> Result<MediaInfo, MediaError> {
        self.ffmpeg()?.probe_downloaded(path, demuxer)
    }

    fn build_proxy(
        &self,
        source: &Path,
        destination: &Path,
        monitor: &dyn Monitor,
    ) -> Result<(), MediaError> {
        self.ffmpeg()?
            .build_proxy(source, destination, ProxySettings::DEFAULT, monitor)
    }

    fn build_still_proxy(&self, source: &Path, destination: &Path) -> Result<(), MediaError> {
        self.ffmpeg()?
            .build_still_proxy(source, destination, ProxySettings::DEFAULT.height)
    }

    fn waveform(&self, path: &Path, peaks_per_second: u32) -> Result<Waveform, MediaError> {
        self.ffmpeg()?.waveform(path, peaks_per_second)
    }

    fn speech_levels(&self, path: &Path, per_second: u32) -> Result<Vec<f32>, MediaError> {
        self.ffmpeg()?.speech_levels(path, per_second)
    }

    fn preview(
        &self,
        plan: &RenderPlan,
        from: Duration,
        size: FrameSize,
        fps: (u32, u32),
    ) -> Result<FrameStream, MediaError> {
        self.ffmpeg()?.preview(plan, from, size, fps)
    }

    fn preview_audio(&self, plan: &RenderPlan, from: Duration) -> Result<PcmStream, MediaError> {
        self.ffmpeg()?.preview_audio(plan, from)
    }

    fn encoders(&self) -> Result<Encoders, MediaError> {
        if let Some(found) = self.encoders.get() {
            return Ok(found.clone());
        }
        let detected = self.ffmpeg()?.detect_encoders();
        Ok(self.encoders.get_or_init(|| detected).clone())
    }

    fn measure_mix(
        &self,
        plan: &RenderPlan,
        monitor: &dyn Monitor,
    ) -> Result<Loudness, MediaError> {
        self.ffmpeg()?.measure_mix_loudness(plan, monitor)
    }

    fn render(
        &self,
        plan: &RenderPlan,
        output: &Output,
        loudness: Option<LoudnessTarget>,
        destination: &Path,
        monitor: &dyn Monitor,
    ) -> Result<(), MediaError> {
        self.ffmpeg()?
            .render(plan, output, loudness, destination, monitor)
    }

    fn measure_loudness(&self, path: &Path, monitor: &dyn Monitor) -> Result<Loudness, MediaError> {
        self.ffmpeg()?.measure_loudness(path, monitor)
    }

    fn compose_thumbnail(
        &self,
        spec: &ThumbnailSpec,
        destination: &Path,
    ) -> Result<(), MediaError> {
        self.ffmpeg()?.compose_thumbnail(spec, destination)
    }

    fn draw_card_text(
        &self,
        picture: &Path,
        layout: &bardo_domain::CardLayout,
        text: &bardo_domain::CardText,
        destination: &Path,
    ) -> Result<(), MediaError> {
        self.ffmpeg()?
            .draw_card_text(picture, layout, text, destination)
    }

    fn bridge_frame(
        &self,
        source: &Path,
        at: Option<Duration>,
        size: Option<(u32, u32)>,
        destination: &Path,
        max_bytes: u64,
    ) -> Result<(), MediaError> {
        self.ffmpeg()?
            .bridge_frame(source, at, size, destination, max_bytes)
    }

    fn fit_picture(
        &self,
        source: &Path,
        destination: &Path,
        max_bytes: u64,
    ) -> Result<(), MediaError> {
        self.ffmpeg()?.fit_picture(source, destination, max_bytes)
    }

    fn small_png(&self, source: &Path, side: u32, destination: &Path) -> Result<(), MediaError> {
        self.ffmpeg()?.small_png(source, side, destination)
    }

    fn frame_picture(
        &self,
        source: &Path,
        at: Duration,
        destination: &Path,
        max_bytes: u64,
    ) -> Result<(), MediaError> {
        self.ffmpeg()?
            .frame_picture(source, at, destination, max_bytes)
    }

    fn board_still(
        &self,
        source: &Path,
        at: Duration,
        lines: u32,
        destination: &Path,
        max_bytes: u64,
    ) -> Result<(), MediaError> {
        self.ffmpeg()?
            .board_still(source, at, lines, destination, max_bytes)
    }

    fn extract_sound(
        &self,
        source: &Path,
        destination: &Path,
        monitor: &dyn Monitor,
    ) -> Result<(), MediaError> {
        self.ffmpeg()?.extract_sound(source, destination, monitor)
    }

    fn encode_speech(&self, source: &Path, destination: &Path) -> Result<(), MediaError> {
        self.ffmpeg()?.encode_speech(source, destination)
    }

    fn rgb_frames(
        &self,
        path: &Path,
        from: Duration,
        length: Duration,
        fps_milli: u32,
        size: (u32, u32),
    ) -> Result<Box<dyn FrameSource>, MediaError> {
        self.ffmpeg()?
            .rgb_frames(path, from, length, fps_milli, size)
    }

    fn gray_writer(
        &self,
        destination: &Path,
        size: (u32, u32),
        fps_milli: u32,
        depth: GrayDepth,
    ) -> Result<Box<dyn GraySink>, MediaError> {
        self.ffmpeg()?
            .gray_writer(destination, size, fps_milli, depth)
    }

    fn gray_frames(
        &self,
        path: &Path,
        size: (u32, u32),
        depth: GrayDepth,
    ) -> Result<Box<dyn GraySource>, MediaError> {
        self.ffmpeg()?.gray_frames(path, size, depth)
    }

    fn video_frames(
        &self,
        path: &Path,
        from: Duration,
        length: Duration,
        fps_milli: u32,
        size: (u32, u32),
    ) -> Result<Box<dyn FrameSource>, MediaError> {
        self.ffmpeg()?
            .video_frames(path, from, length, fps_milli, size)
    }

    fn control_writer(
        &self,
        destination: &Path,
        output: &ControlOutput,
        voice: &VoiceCut,
    ) -> Result<Box<dyn FrameSink>, MediaError> {
        self.ffmpeg()?.control_writer(destination, output, voice)
    }

    fn composed_writer(
        &self,
        destination: &Path,
        size: (u32, u32),
        encoder: VideoEncoder,
    ) -> Result<Box<dyn FrameSink>, MediaError> {
        self.ffmpeg()?.composed_writer(destination, size, encoder)
    }

    fn filmed_writer(
        &self,
        destination: &Path,
        encoder: VideoEncoder,
    ) -> Result<Box<dyn FrameSink>, MediaError> {
        self.ffmpeg()?.filmed_writer(destination, encoder)
    }

    fn guide_writer(
        &self,
        destination: &Path,
        size: (u32, u32),
        fps: u32,
        encoder: VideoEncoder,
    ) -> Result<Box<dyn FrameSink>, MediaError> {
        self.ffmpeg()?.guide_writer(destination, size, fps, encoder)
    }

    fn plate_writer(
        &self,
        destination: &Path,
        size: (u32, u32),
        encoder: VideoEncoder,
    ) -> Result<Box<dyn FrameSink>, MediaError> {
        self.ffmpeg()?.plate_writer(destination, size, encoder)
    }

    fn join_video(
        &self,
        parts: &[VideoPart],
        size: (u32, u32),
        fps: u32,
        encoder: VideoEncoder,
        destination: &Path,
        monitor: &dyn Monitor,
    ) -> Result<(), MediaError> {
        self.ffmpeg()?
            .join_video(parts, size, fps, encoder, destination, monitor)
    }

    fn cut_recording(
        &self,
        source: &Path,
        output: &ControlOutput,
        voice: &VoiceCut,
        destination: &Path,
        monitor: &dyn Monitor,
    ) -> Result<(), MediaError> {
        self.ffmpeg()?
            .cut_recording(source, output, voice, destination, monitor)
    }

    fn cover_picture(&self, path: &Path, size: (u32, u32)) -> Result<RgbFrame, MediaError> {
        self.ffmpeg()?.cover_picture(path, size)
    }

    fn whole_still(&self, path: &Path) -> Result<RgbFrame, MediaError> {
        crate::whole_still(path)
    }

    fn analysis_copy(
        &self,
        source: &Path,
        start: Duration,
        length: Duration,
        destination: &Path,
        monitor: &dyn Monitor,
    ) -> Result<Vec<Duration>, MediaError> {
        self.ffmpeg()?
            .analysis_copy(source, start, length, destination, monitor)
    }

    fn excerpt_loudness(
        &self,
        source: &Path,
        start: Duration,
        length: Duration,
        monitor: &dyn Monitor,
    ) -> Result<Option<Loudness>, MediaError> {
        self.ffmpeg()?
            .excerpt_loudness(source, start, length, monitor)
    }

    fn sound_part(
        &self,
        source: &Path,
        start: Duration,
        length: Duration,
        destination: &Path,
        monitor: &dyn Monitor,
    ) -> Result<(), MediaError> {
        self.ffmpeg()?
            .sound_part(source, start, length, destination, monitor)
    }

    fn pause_before(
        &self,
        source: &Path,
        mark: Duration,
        window: Duration,
    ) -> Result<Duration, MediaError> {
        self.ffmpeg()?.pause_before(source, mark, window)
    }

    fn cut_piece(
        &self,
        source: &Path,
        stretch: (Duration, Duration),
        encoder: VideoEncoder,
        picture: &Path,
        sound: &Path,
        monitor: &dyn Monitor,
    ) -> Result<PieceCut, MediaError> {
        self.ffmpeg()?
            .cut_piece(source, stretch, encoder, picture, sound, monitor)
    }

    fn read_voice(&self, path: &Path) -> Result<VoiceSound, MediaError> {
        self.ffmpeg()?.read_voice(path)
    }

    fn write_voice(&self, sound: &VoiceSound, destination: &Path) -> Result<(), MediaError> {
        self.ffmpeg()?.write_voice(sound, destination)
    }

    fn shot_changes(
        &self,
        source: &Path,
        start: Duration,
        length: Duration,
        notes: &Path,
        monitor: &dyn Monitor,
    ) -> Result<Vec<Duration>, MediaError> {
        self.ffmpeg()?
            .shot_changes(source, start, length, notes, monitor)
    }
}

/// Reads the analysis copy for an analyst that reads locally (#588).
impl bardo_domain::VideoReader for BundledFfmpeg {
    fn video(&self, path: &Path) -> Result<bardo_domain::LocalVideo, bardo_domain::VideoReadError> {
        let info = self
            .ffmpeg()
            .and_then(|ffmpeg| ffmpeg.probe(path))
            .map_err(read_failed)?;
        let video = info
            .video
            .ok_or_else(|| bardo_domain::VideoReadError("the copy has no picture".to_owned()))?;
        Ok(bardo_domain::LocalVideo {
            length: info.duration,
            width: video.width,
            height: video.height,
            fps: video.fps(),
            has_sound: info.audio.is_some(),
        })
    }

    fn frames(
        &self,
        path: &Path,
        read: &bardo_domain::FramesRead,
    ) -> Result<Vec<bardo_domain::ReadFrame>, bardo_domain::VideoReadError> {
        self.ffmpeg()
            .and_then(|ffmpeg| ffmpeg.read_frames(path, read))
            .map_err(read_failed)
    }

    fn sound(
        &self,
        path: &Path,
        start: Duration,
        end: Duration,
    ) -> Result<Vec<u8>, bardo_domain::VideoReadError> {
        self.ffmpeg()
            .and_then(|ffmpeg| ffmpeg.read_sound(path, start, end))
            .map_err(read_failed)
    }
}

/// A sidecar failure as a read's: its words, which name no path of the
/// user's (the copy lives in a folder of Bardo's own).
/// A read that failed, in words that name no path and quote no decoder:
/// the failure reaches the job's text, where a path does not belong.
fn read_failed(_error: MediaError) -> bardo_domain::VideoReadError {
    bardo_domain::VideoReadError("the sidecar could not read it".to_owned())
}
