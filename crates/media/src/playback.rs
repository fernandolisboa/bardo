//! Audio playback on the default output device (rodio). Playback opens
//! paused at the start; the caller plays, pauses, seeks and reads the
//! position, which is what drives word highlighting. Files are MP3 unless
//! their name says WAV. A [`PcmStream`] plays as it arrives, and its
//! position (what has been played of it) is the editor preview's clock.
//! One thing is heard at a time: what starts to play pauses what played
//! before it ([`Floor`]).

use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};

use crate::{AudioFormat, Chunk, PcmStream};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlaybackError {
    /// No output device, or the system refused to open it.
    #[error("no audio output: {0}")]
    NoOutput(String),
    /// The file is missing or not audio this player decodes.
    #[error("cannot play the file: {0}")]
    Unreadable(String),
}

/// One file loaded for playback. Not `Send`: it lives with the view that
/// plays it.
pub trait Playback {
    fn play(&mut self) -> Result<(), PlaybackError>;
    fn pause(&mut self);
    /// Playing right now: not paused and not at the end.
    fn is_playing(&self) -> bool;
    /// Moves to `position`, back or on; at the very end, or past it, some
    /// files have nothing to go to and it fails.
    fn seek(&mut self, position: Duration) -> Result<(), PlaybackError>;
    /// Where playback is in the file.
    fn position(&self) -> Duration;
}

/// A stream being played. Not `Send`, like [`Playback`]; dropping it stops
/// the sound.
pub trait StreamPlayback {
    fn play(&mut self);
    fn pause(&mut self);
    /// Not playing: never started, paused, or paused by something else
    /// that started to play since.
    fn is_paused(&self) -> bool;
    /// Whether the stream's first samples have arrived.
    fn is_buffered(&self) -> bool;
    /// How much of the stream has been played. Waiting for samples that
    /// have not arrived yet plays silence and does not count.
    fn position(&self) -> Duration;
    /// Whether the stream ended and everything in it was played.
    fn has_ended(&self) -> bool;
}

/// Opens files and streams for playback. Shared by the app: what one of
/// them plays pauses what another was playing.
pub trait AudioOutput: Send + Sync {
    /// Loads `path` paused at the start.
    fn open(&self, path: &Path) -> Result<Box<dyn Playback>, PlaybackError>;

    /// Plays `stream` as it arrives, paused until `play`.
    fn stream(&self, stream: PcmStream) -> Result<Box<dyn StreamPlayback>, PlaybackError>;
}

/// What can be made to stop for something else to be heard.
trait Quiets: Send + Sync {
    fn quiet(&self);
}

impl Quiets for Player {
    fn quiet(&self) {
        self.pause();
    }
}

/// Who is heard: one at a time. It holds no one alive.
struct Floor<T>(Mutex<Weak<T>>);

impl<T> Default for Floor<T> {
    fn default() -> Self {
        Floor(Mutex::new(Weak::new()))
    }
}

impl<T: Quiets> Floor<T> {
    /// `who` is about to play: whoever played last pauses.
    fn take(&self, who: &Arc<T>) {
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let before = std::mem::replace(&mut *held, Arc::downgrade(who));
        if let Some(before) = before.upgrade()
            && !Arc::ptr_eq(&before, who)
        {
            before.quiet();
        }
    }
}

/// Plays through the system's default output device.
#[derive(Default)]
pub struct DeviceAudio {
    floor: Arc<Floor<Player>>,
}

impl AudioOutput for DeviceAudio {
    fn open(&self, path: &Path) -> Result<Box<dyn Playback>, PlaybackError> {
        let (sink, player) = match DeviceAudio::open_player() {
            Ok((sink, player)) => (Heard::Device(sink), player),
            #[cfg(feature = "qa-replay")]
            Err(PlaybackError::NoOutput(_)) => {
                let (nowhere, player) = nowhere::open_player();
                (Heard::Nowhere(nowhere), player)
            }
            Err(error) => return Err(error),
        };
        let mut playback = DevicePlayback {
            _sink: sink,
            player,
            floor: Arc::clone(&self.floor),
            path: path.to_owned(),
        };
        playback.load()?;
        Ok(Box::new(playback))
    }

    fn stream(&self, stream: PcmStream) -> Result<Box<dyn StreamPlayback>, PlaybackError> {
        let (sink, player) = DeviceAudio::open_player()?;
        let source = PcmSource::new(stream);
        let clock = source.clock();
        player.append(source);
        Ok(Box::new(DeviceStream {
            _sink: sink,
            player,
            floor: Arc::clone(&self.floor),
            clock,
        }))
    }
}

/// What has been played of a stream, shared between the audio thread and
/// whoever reads the position.
#[derive(Debug)]
pub struct PcmClock {
    played: AtomicU64,
    ended: AtomicBool,
    buffered: Arc<AtomicBool>,
    channels: u16,
    sample_rate: u32,
}

impl PcmClock {
    pub fn position(&self) -> Duration {
        let samples = self.played.load(Ordering::Acquire);
        let per_second = u128::from(self.channels.max(1)) * u128::from(self.sample_rate.max(1));
        Duration::from_nanos((u128::from(samples) * 1_000_000_000 / per_second) as u64)
    }

    pub fn has_ended(&self) -> bool {
        self.ended.load(Ordering::Acquire)
    }

    pub fn is_buffered(&self) -> bool {
        self.buffered.load(Ordering::Acquire)
    }
}

/// A [`PcmStream`] as a rodio source: plays chunks as they arrive, and
/// silence while the next one is late (without counting it as played).
pub struct PcmSource {
    stream: PcmStream,
    chunk: Vec<f32>,
    next: usize,
    /// Silent samples left to finish a frame of silence.
    silence: u16,
    clock: Arc<PcmClock>,
}

impl PcmSource {
    pub fn new(stream: PcmStream) -> PcmSource {
        let clock = Arc::new(PcmClock {
            played: AtomicU64::new(0),
            ended: AtomicBool::new(false),
            buffered: stream.buffered_flag(),
            channels: stream.channels,
            sample_rate: stream.sample_rate,
        });
        PcmSource {
            stream,
            chunk: Vec::new(),
            next: 0,
            silence: 0,
            clock,
        }
    }

    pub fn clock(&self) -> Arc<PcmClock> {
        Arc::clone(&self.clock)
    }
}

impl Iterator for PcmSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.silence > 0 {
            self.silence -= 1;
            return Some(0.0);
        }
        if self.next >= self.chunk.len() {
            match self.stream.try_next_chunk() {
                Chunk::Ready(chunk) => {
                    self.chunk = chunk;
                    self.next = 0;
                }
                // Late: a frame of silence, so the device keeps going and
                // the channels stay in place (chunks hold whole frames).
                Chunk::Late => {
                    self.silence = self.stream.channels.max(1) - 1;
                    return Some(0.0);
                }
                Chunk::Ended => {
                    self.clock.ended.store(true, Ordering::Release);
                    return None;
                }
            }
            if self.chunk.is_empty() {
                self.silence = self.stream.channels.max(1) - 1;
                return Some(0.0);
            }
        }
        let sample = self.chunk[self.next];
        self.next += 1;
        self.clock.played.fetch_add(1, Ordering::AcqRel);
        Some(sample)
    }
}

impl Source for PcmSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> rodio::ChannelCount {
        NonZero::new(self.stream.channels.max(1)).expect("at least one channel")
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        NonZero::new(self.stream.sample_rate.max(1)).expect("a positive rate")
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

struct DeviceStream {
    /// Dropping it closes the device; kept for as long as the player.
    _sink: MixerDeviceSink,
    player: Arc<Player>,
    floor: Arc<Floor<Player>>,
    clock: Arc<PcmClock>,
}

impl StreamPlayback for DeviceStream {
    fn play(&mut self) {
        self.floor.take(&self.player);
        self.player.play();
    }

    fn pause(&mut self) {
        self.player.pause();
    }

    fn is_paused(&self) -> bool {
        self.player.is_paused()
    }

    fn is_buffered(&self) -> bool {
        self.clock.is_buffered()
    }

    fn position(&self) -> Duration {
        self.clock.position()
    }

    fn has_ended(&self) -> bool {
        self.clock.has_ended()
    }
}

impl DeviceAudio {
    fn open_player() -> Result<(MixerDeviceSink, Arc<Player>), PlaybackError> {
        let mut sink = DeviceSinkBuilder::open_default_sink()
            .map_err(|error| PlaybackError::NoOutput(error.to_string()))?;
        sink.log_on_drop(false);
        let player = Player::connect_new(sink.mixer());
        player.pause();
        Ok((sink, Arc::new(player)))
    }
}

/// Decodes `data`, MP3 unless `format` says otherwise. It is told that the
/// file can be read again from anywhere: without that it only seeks
/// forward. Its size is not given: a joined MP3 says nothing of its length,
/// and what the decoder would guess from the size cuts its end.
fn decoder<R: Read + Seek + Send + Sync + 'static>(
    data: R,
    format: Option<AudioFormat>,
) -> Result<Decoder<R>, PlaybackError> {
    Decoder::builder()
        .with_data(data)
        .with_hint(match format {
            Some(AudioFormat::Wav) => "wav",
            Some(AudioFormat::Mp3) | None => "mp3",
        })
        .with_seekable(true)
        .build()
        .map_err(|error| PlaybackError::Unreadable(error.to_string()))
}

/// Where a file's sound goes. Dropping it closes that.
enum Heard {
    Device(#[allow(dead_code)] MixerDeviceSink),
    #[cfg(feature = "qa-replay")]
    Nowhere(#[allow(dead_code)] nowhere::Nowhere),
}

/// What stands in for the sound device a QA machine has not: it takes the
/// sound at the pace it would be heard, so that the words of a narration
/// light up in time.
#[cfg(feature = "qa-replay")]
mod nowhere {
    use std::time::Instant;

    use super::*;

    const RATE: u32 = 44_100;
    const PACE: Duration = Duration::from_millis(5);

    pub struct Nowhere(Arc<AtomicBool>);

    impl Drop for Nowhere {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }

    pub fn open_player() -> (Nowhere, Arc<Player>) {
        let one = NonZero::new(1).expect("a channel");
        let rate = NonZero::new(RATE).expect("a rate");
        let (mixer, mut sound) = rodio::mixer::mixer(one, rate);
        let player = Player::connect_new(&mixer);
        player.pause();
        let closed = Arc::new(AtomicBool::new(false));
        let over = Arc::clone(&closed);
        std::thread::spawn(move || {
            // The mixer ends with no source in it; the player keeps one.
            let _mixer = mixer;
            let (start, mut taken) = (Instant::now(), 0);
            while !over.load(Ordering::Acquire) {
                let due = start.elapsed().as_millis() as u64 * u64::from(RATE) / 1_000;
                for _ in taken..due {
                    sound.next();
                }
                taken = due;
                std::thread::sleep(PACE);
            }
        });
        (Nowhere(closed), Arc::new(player))
    }
}

struct DevicePlayback {
    /// Kept for as long as the player.
    _sink: Heard,
    player: Arc<Player>,
    floor: Arc<Floor<Player>>,
    path: PathBuf,
}

impl DevicePlayback {
    fn load(&mut self) -> Result<(), PlaybackError> {
        let file =
            File::open(&self.path).map_err(|error| PlaybackError::Unreadable(error.to_string()))?;
        let name = self.path.file_name().and_then(|name| name.to_str());
        let format = name.and_then(AudioFormat::from_file_name);
        self.player.append(decoder(BufReader::new(file), format)?);
        Ok(())
    }

    /// Loads the file again once it played to the end, so play and seek
    /// work after the end as they did before it.
    fn reload_if_ended(&mut self) -> Result<(), PlaybackError> {
        if self.player.empty() {
            self.player.pause();
            self.load()?;
        }
        Ok(())
    }
}

impl Playback for DevicePlayback {
    fn play(&mut self) -> Result<(), PlaybackError> {
        self.reload_if_ended()?;
        self.floor.take(&self.player);
        self.player.play();
        Ok(())
    }

    fn pause(&mut self) {
        self.player.pause();
    }

    fn is_playing(&self) -> bool {
        !self.player.is_paused() && !self.player.empty()
    }

    fn seek(&mut self, position: Duration) -> Result<(), PlaybackError> {
        self.reload_if_ended()?;
        self.player
            .try_seek(position)
            .map_err(|error| PlaybackError::Unreadable(error.to_string()))
    }

    fn position(&self) -> Duration {
        self.player.get_pos()
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::mp3;

    #[derive(Default)]
    struct Voice(AtomicBool);

    impl Quiets for Voice {
        fn quiet(&self) {
            self.0.store(true, Ordering::Release);
        }
    }

    impl Voice {
        fn quieted(&self) -> bool {
            self.0.swap(false, Ordering::AcqRel)
        }
    }

    #[test]
    fn what_starts_to_play_pauses_what_played_before() {
        let floor = Floor::default();
        let (first, second) = (Arc::new(Voice::default()), Arc::new(Voice::default()));
        floor.take(&first);
        floor.take(&first);
        assert!(!first.quieted(), "its own play does not pause it");
        floor.take(&second);
        assert!(first.quieted());
        floor.take(&first);
        assert!(second.quieted());
        assert!(!first.quieted());
        // One that closed is no one to pause, and is not kept.
        let gone = Arc::downgrade(&first);
        drop(first);
        assert!(gone.upgrade().is_none());
        floor.take(&second);
        assert!(!second.quieted());
    }

    const TONE: &[u8] = include_bytes!("../tests/fixtures/tone-1s.mp3");

    /// Decodes without an output device and measures what a player hears.
    fn decoded_duration(bytes: Vec<u8>) -> Duration {
        let decoder = decoder(Cursor::new(bytes), None).unwrap();
        let rate = decoder.sample_rate().get() as u64;
        let channels = decoder.channels().get() as u64;
        let samples = decoder.count() as u64;
        Duration::from_nanos(samples * 1_000_000_000 / (rate * channels))
    }

    #[cfg(feature = "qa-replay")]
    #[test]
    fn with_no_sound_device_a_file_is_played_in_time() {
        let (_nowhere, player) = nowhere::open_player();
        player.append(decoder(Cursor::new(TONE.to_vec()), None).unwrap());
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(player.get_pos(), Duration::ZERO, "paused until played");
        let started = std::time::Instant::now();
        player.play();
        while player.get_pos() < Duration::from_millis(300) {
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "it stands still"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        let at = player.get_pos();
        // What is taken at once is less than half a second.
        let most = started.elapsed() + Duration::from_millis(500);
        assert!(at < most, "{at:?} of {most:?}");
        player.try_seek(Duration::from_millis(100)).unwrap();
        assert!(player.get_pos() < at);
    }

    #[test]
    fn a_stream_source_plays_its_samples_and_counts_them() {
        let stream = PcmStream::from_samples(2, 4, vec![0.1, 0.2, 0.3, 0.4]);
        let mut source = PcmSource::new(stream);
        let clock = source.clock();
        assert!(clock.is_buffered());
        let played: Vec<f32> = source.by_ref().collect();
        assert_eq!(played, vec![0.1, 0.2, 0.3, 0.4]);
        assert_eq!(clock.position(), Duration::from_millis(500));
        assert!(clock.has_ended());
    }

    #[test]
    fn a_late_stream_plays_silence_without_moving_the_clock() {
        let (stream, sender) = PcmStream::channel(1, 10, 2, None);
        let mut source = PcmSource::new(stream);
        let clock = source.clock();
        assert_eq!(source.next(), Some(0.0));
        assert_eq!(clock.position(), Duration::ZERO);
        sender.send(vec![0.5]);
        assert_eq!(source.next(), Some(0.5));
        assert_eq!(clock.position(), Duration::from_millis(100));
        drop(sender);
        assert_eq!(source.next(), None);
        assert!(clock.has_ended());
    }

    #[test]
    fn wav_decodes_to_the_length_its_header_says() {
        let wav = crate::audio::tests::silent_wav(2);
        let decoder = decoder(Cursor::new(wav), Some(AudioFormat::Wav)).unwrap();
        let rate = decoder.sample_rate().get() as u64;
        let channels = decoder.channels().get() as u64;
        let samples = decoder.count() as u64;
        assert_eq!(
            Duration::from_nanos(samples * 1_000_000_000 / (rate * channels)),
            Duration::from_secs(2)
        );
    }

    /// How much is left to hear from `at`, after what was heard before.
    fn left_from(decoder: &mut Decoder<Cursor<Vec<u8>>>, at: Duration) -> Duration {
        decoder
            .try_seek(at)
            .unwrap_or_else(|error| panic!("{at:?}: {error}"));
        let per_second =
            u64::from(decoder.sample_rate().get()) * u64::from(decoder.channels().get());
        Duration::from_nanos(decoder.by_ref().count() as u64 * 1_000_000_000 / per_second)
    }

    #[test]
    fn a_file_is_gone_through_back_and_on() {
        let joined = mp3::join(&[TONE, TONE, TONE, TONE]).unwrap();
        let wav = crate::audio::tests::silent_wav(4);
        for (bytes, length, format) in [
            (joined.bytes, joined.duration, AudioFormat::Mp3),
            (wav, Duration::from_secs(4), AudioFormat::Wav),
        ] {
            let mut decoder = decoder(Cursor::new(bytes), Some(format)).unwrap();
            // Each time everything is heard to the end first, so all but
            // the last go back.
            let near_end = length - Duration::from_millis(100);
            for at in [2_500, 500, 3_000, 0]
                .map(Duration::from_millis)
                .into_iter()
                .chain([near_end])
            {
                let left = left_from(&mut decoder, at);
                let off = left.abs_diff(length - at);
                assert!(
                    off < Duration::from_millis(90),
                    "{format:?} from {at:?}: {left:?}"
                );
            }
        }
    }

    #[test]
    fn a_joined_stream_decodes_to_the_length_its_frames_say() {
        let joined = mp3::join(&[TONE, TONE, TONE]).unwrap();
        let heard = decoded_duration(joined.bytes);
        let diff = heard.abs_diff(joined.duration);
        // A decoder may trim the first frame's delay; never more.
        assert!(
            diff <= Duration::from_millis(60),
            "{heard:?} vs {:?}",
            joined.duration
        );
    }
}
