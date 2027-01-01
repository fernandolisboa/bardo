//! The ffmpeg sidecar against the short clips in `tests/fixtures`. Needs
//! the pinned build: `cargo xtask fetch-ffmpeg` (CI does it).

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::time::Duration;

use bardo_domain::{CaptionHighlight, CaptionStyle, Finish, TransitionKind, VideoCodec};
use bardo_media::ffmpeg::{
    AudioClip, AudioTrack, CaptionLine, CaptionTrack, ClipSource, ControlOutput, CreditPlace,
    CreditText, Dip, Duck, Ffmpeg, FrameSize, Framing, LoudnessTarget, MIN_VERSION, MediaError,
    Monitor, Motion, Output, ProxyCodec, ProxySettings, RenderPlan, Slowed, ThumbnailSpec,
    Transition, VideoClip, VideoEncoder, View, VoiceCut,
};

fn ffmpeg() -> Ffmpeg {
    Ffmpeg::locate().expect("ffmpeg not found: run `cargo xtask fetch-ffmpeg`")
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn secs(seconds: f64) -> Duration {
    Duration::from_secs_f64(seconds)
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bardo-media-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn close(actual: Duration, expected: f64, tolerance: f64) -> bool {
    (actual.as_secs_f64() - expected).abs() <= tolerance
}

/// Records progress and stops once asked.
#[derive(Default)]
struct Recorder {
    progress: RefCell<Vec<f32>>,
    stop: Cell<bool>,
}

impl Monitor for Recorder {
    fn should_stop(&self) -> bool {
        self.stop.get()
    }

    fn progress(&self, fraction: f32) {
        self.progress.borrow_mut().push(fraction);
    }
}

/// Two clips with sound, a voice and a quieter music bed: the shape of a
/// short with narration, in 3.5 seconds.
fn short_plan() -> RenderPlan {
    RenderPlan {
        video: vec![
            VideoClip {
                source: ClipSource::Video(fixture("clip-a.mp4")),
                start: secs(0.5),
                duration: secs(1.5),
                framing: Framing::Crop { x: 0.5, y: 0.5 },
                transition: None,
                motion: None,
                depth: None,
                slowed: None,
                offset: std::time::Duration::ZERO,
                last_frame: None,
                finish: Finish::None,
            },
            VideoClip {
                source: ClipSource::Video(fixture("clip-b.mp4")),
                start: Duration::ZERO,
                duration: secs(2.0),
                framing: Framing::Crop { x: 0.0, y: 0.5 },
                transition: None,
                motion: None,
                depth: None,
                slowed: None,
                offset: std::time::Duration::ZERO,
                last_frame: None,
                finish: Finish::None,
            },
        ],
        audio: vec![
            AudioTrack {
                clips: vec![AudioClip {
                    source: fixture("voice-3s.mp3"),
                    start: Duration::ZERO,
                    duration: secs(3.0),
                    at: secs(0.25),
                    gain_db: 0.0,
                    fade_in: Duration::ZERO,
                    fade_out: Duration::ZERO,
                    skipped: Duration::ZERO,
                    clocked: false,
                }],
                gain_db: 0.0,
                duck: None,
            },
            AudioTrack {
                clips: vec![AudioClip {
                    source: fixture("music-4s.mp3"),
                    start: Duration::ZERO,
                    duration: secs(4.0),
                    at: Duration::ZERO,
                    gain_db: 0.0,
                    fade_in: Duration::ZERO,
                    fade_out: Duration::ZERO,
                    skipped: Duration::ZERO,
                    clocked: false,
                }],
                gain_db: -12.0,
                duck: None,
            },
        ],
        captions: None,
        skipped: Duration::ZERO,
        credits: Vec::new(),
        extras: Default::default(),
    }
}

fn vertical(encoder: VideoEncoder) -> Output {
    Output {
        size: FrameSize::new(360, 640),
        fps: (30, 1),
        encoder,
        video_bitrate: 2_000_000,
        audio_bitrate: 128_000,
    }
}

const TARGET: LoudnessTarget = LoudnessTarget {
    integrated: -14.0,
    true_peak: -1.5,
};

#[test]
fn finds_a_recent_enough_build() {
    assert!(ffmpeg().version() >= MIN_VERSION);
}

#[test]
fn probes_streams_and_duration() {
    let info = ffmpeg().probe(&fixture("clip-a.mp4")).unwrap();
    assert!(close(info.duration, 2.0, 0.05), "{:?}", info.duration);
    let video = info.video.unwrap();
    assert_eq!(
        (video.codec.as_str(), video.width, video.height),
        ("h264", 320, 180)
    );
    assert_eq!(video.frame_rate, (30, 1));
    assert_eq!(info.audio.unwrap().codec, "aac");

    let voice = ffmpeg().probe(&fixture("voice-3s.mp3")).unwrap();
    assert!(voice.video.is_none());
    assert!(close(voice.duration, 3.0, 0.1));
}

#[test]
fn a_downloaded_file_is_read_with_its_own_demuxer_and_the_file_protocol_alone() {
    let info = ffmpeg()
        .probe_downloaded(&fixture("clip-a.mp4"), "mov")
        .unwrap();
    assert_eq!(info.video.unwrap().width, 320);

    // A playlist in a downloaded file is not followed, whatever it names.
    let playlist = std::env::temp_dir().join(format!("bardo-found-{}.mp4", std::process::id()));
    std::fs::write(
        &playlist,
        "#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXTINF:2,\nhttps://example.com/a.ts\n#EXT-X-ENDLIST\n",
    )
    .unwrap();
    assert!(ffmpeg().probe_downloaded(&playlist, "mov").is_err());
    // Nor is a playlist read as one.
    let as_playlist = ffmpeg().probe_downloaded(&playlist, "hls");
    let _ = std::fs::remove_file(&playlist);
    assert!(as_playlist.is_err());
}

#[test]
fn probing_a_missing_file_fails_with_ffprobes_message() {
    let error = ffmpeg().probe(&fixture("missing.mp4")).unwrap_err();
    assert!(matches!(error, MediaError::Failed { .. }), "{error}");
}

#[test]
fn probing_a_file_that_is_not_media_fails() {
    let path = scratch("not-media").join("song.mp3");
    std::fs::write(&path, b"this is not an mp3 at all, only text").unwrap();
    let error = ffmpeg().probe(&path).unwrap_err();
    assert!(matches!(error, MediaError::Failed { .. }), "{error}");
}

#[test]
fn a_still_image_probes_as_a_picture_with_no_length() {
    // Imports tell images apart from video by this.
    let probed = ffmpeg().probe(&fixture("still-640x360.png"));
    match probed {
        Err(MediaError::Parse(_)) => {}
        Ok(info) => assert!(info.duration.is_zero() && info.audio.is_none(), "{info:?}"),
        Err(error) => panic!("{error}"),
    }
}

#[test]
fn grabs_one_frame_scaled() {
    let size = FrameSize::new(160, 90);
    let frame = ffmpeg()
        .frame_at(&fixture("clip-a.mp4"), secs(1.0), size)
        .unwrap();
    assert_eq!(frame.bgra.len(), size.bgra_len());
    assert!(frame.bgra.chunks(4).any(|pixel| pixel[..3] != [0, 0, 0]));
    assert!(frame.bgra.chunks(4).all(|pixel| pixel[3] == 255));
}

#[test]
fn streams_frames_from_a_point_at_a_steady_rate() {
    let stream = ffmpeg()
        .frames(
            &fixture("clip-a.mp4"),
            secs(0.5),
            FrameSize::new(160, 90),
            (10, 1),
        )
        .unwrap();
    let frames: Vec<_> = stream.collect();
    assert!((14..=16).contains(&frames.len()), "{} frames", frames.len());
    assert_eq!(frames[0].at, secs(0.5));
    assert_eq!(frames[1].at, secs(0.6));
}

#[test]
fn waveform_follows_the_audio() {
    let waveform = ffmpeg().waveform(&fixture("voice-3s.mp3"), 10).unwrap();
    assert_eq!(waveform.peaks_per_second, 10);
    assert!(
        (29..=31).contains(&waveform.peaks.len()),
        "{}",
        waveform.peaks.len()
    );
    // The fixture is ffmpeg's test tone (1/8 of full scale) at half volume.
    let middle = waveform.peaks[15];
    assert!((0.05..=0.07).contains(&middle), "{middle}");
}

/// A narration read in parts is one file: its peaks keep its clock to the
/// end, so a wave drawn by the time shows each word where it is heard.
#[test]
fn the_peaks_of_joined_parts_end_with_the_sound() {
    let part = std::fs::read(fixture("voice-3s.mp3")).unwrap();
    let joined = bardo_media::mp3::join(&[&part, &part, &part, &part]).unwrap();
    let file = scratch("joined").join("narration.mp3");
    std::fs::write(&file, &joined.bytes).unwrap();
    let waveform = ffmpeg().waveform(&file, 50).unwrap();
    let heard = Duration::from_millis(waveform.peaks.len() as u64 * 20);
    let off = heard.abs_diff(joined.duration);
    assert!(off <= Duration::from_millis(80), "{heard:?} of {joined:?}");
}

#[test]
fn builds_proxies_in_both_codecs() {
    let ffmpeg = ffmpeg();
    let dir = scratch("proxy");
    for (codec, name, expected) in [
        (ProxyCodec::Mjpeg, "a-mjpeg.mkv", "mjpeg"),
        (
            ProxyCodec::H264(VideoEncoder::OpenH264),
            "a-h264.mkv",
            "h264",
        ),
    ] {
        let destination = dir.join(name);
        let recorder = Recorder::default();
        ffmpeg
            .build_proxy(
                &fixture("clip-a.mp4"),
                &destination,
                ProxySettings { height: 90, codec },
                &recorder,
            )
            .unwrap();
        let info = ffmpeg.probe(&destination).unwrap();
        let video = info.video.unwrap();
        assert_eq!(
            (video.codec.as_str(), video.width, video.height),
            (expected, 160, 90)
        );
        assert!(info.audio.is_some());
        assert!(close(info.duration, 2.0, 0.1));
        assert!(!dir.join(name.replace(".mkv", ".partial.mkv")).exists());
    }
}

#[test]
fn software_encoding_always_works() {
    let encoders = ffmpeg().detect_encoders();
    assert!(
        encoders.working.contains(&VideoEncoder::OpenH264),
        "{encoders:?}"
    );
    assert!(!encoders.software(VideoCodec::H264).unwrap().is_hardware());
}

#[test]
fn renders_a_vertical_short_at_the_loudness_target() {
    let ffmpeg = ffmpeg();
    let dir = scratch("render");
    let destination = dir.join("short.mp4");
    let recorder = Recorder::default();
    ffmpeg
        .render(
            &short_plan(),
            &vertical(VideoEncoder::OpenH264),
            Some(TARGET),
            &destination,
            &recorder,
        )
        .unwrap();

    let info = ffmpeg.probe(&destination).unwrap();
    assert!(close(info.duration, 3.5, 0.1), "{:?}", info.duration);
    let video = info.video.unwrap();
    assert_eq!(
        (video.codec.as_str(), video.width, video.height),
        ("h264", 360, 640)
    );
    assert_eq!(video.frame_rate, (30, 1));
    let audio = info.audio.unwrap();
    assert_eq!(
        (audio.codec.as_str(), audio.sample_rate, audio.channels),
        ("aac", 48_000, 2)
    );

    // A Reel as Instagram takes it: MP4 with its index first (fast start),
    // H.264, 23 to 60 fps.
    let layout = bardo_domain::mp4_layout(&mut std::fs::File::open(&destination).unwrap()).unwrap();
    let reel = bardo_domain::ReelFile {
        layout,
        codec: Some(video.codec.clone()),
        width: video.width,
        fps: video.fps(),
        duration: info.duration,
        size: std::fs::metadata(&destination).unwrap().len(),
    };
    assert_eq!(bardo_domain::check_reel(&reel), [], "{layout:?}");

    let loudness = ffmpeg.measure_loudness(&destination, &()).unwrap();
    assert!(
        (loudness.integrated - TARGET.integrated).abs() <= 1.0,
        "integrated {} LUFS",
        loudness.integrated
    );
    // Under the -1 dBTP networks ask for, after AAC.
    assert!(
        loudness.true_peak <= -1.0,
        "true peak {}",
        loudness.true_peak
    );

    let progress = recorder.progress.borrow();
    assert!(
        progress.windows(2).all(|pair| pair[0] <= pair[1]),
        "{progress:?}"
    );
    assert!(
        progress.last().is_some_and(|last| *last > 0.9),
        "{progress:?}"
    );
}

#[test]
fn the_limiter_holds_the_peaks_a_gain_lifts_over_the_ceiling() {
    // A -12 dBTP ceiling under a -9 LUFS target: the gain lifts the
    // short's peaks well over it, and the limiter holds them under it
    // through AAC.
    let ffmpeg = ffmpeg();
    let dir = scratch("limited");
    let destination = dir.join("short.mp4");
    let target = LoudnessTarget {
        integrated: -9.0,
        true_peak: -12.0,
    };
    let plan = short_plan();
    let mix = ffmpeg.measure_mix_loudness(&plan, &()).unwrap();
    let lifted = mix.true_peak + (target.integrated - mix.integrated);
    assert!(lifted > target.true_peak + 3.0, "{mix:?}");
    ffmpeg
        .render(
            &plan,
            &vertical(VideoEncoder::OpenH264),
            Some(target),
            &destination,
            &(),
        )
        .unwrap();
    let loudness = ffmpeg.measure_loudness(&destination, &()).unwrap();
    assert!(
        loudness.true_peak <= target.true_peak + 0.5,
        "true peak {}",
        loudness.true_peak
    );
    assert!(
        loudness.integrated <= target.integrated,
        "integrated {} LUFS",
        loudness.integrated
    );
}

#[test]
fn renders_with_every_working_encoder() {
    // NVENC, AMF, QSV and Media Foundation join on machines that have them;
    // OpenH264 and Kvazaar everywhere.
    let ffmpeg = ffmpeg();
    let dir = scratch("encoders");
    for encoder in ffmpeg.detect_encoders().working {
        let destination = dir.join(format!("{}.mp4", encoder.name()));
        ffmpeg
            .render(&short_plan(), &vertical(encoder), None, &destination, &())
            .unwrap_or_else(|error| panic!("{}: {error}", encoder.name()));
        let video = ffmpeg.probe(&destination).unwrap().video.unwrap();
        assert_eq!(
            (video.codec.as_str(), video.height),
            (encoder.codec().code(), 640),
            "{}",
            encoder.name()
        );
    }
}

#[test]
fn renders_hevc_in_software_at_a_quieter_target() {
    // A preset may ask for HEVC and its own loudness target; Kvazaar is the
    // software HEVC encoder every machine has.
    let ffmpeg = ffmpeg();
    let encoder = ffmpeg
        .detect_encoders()
        .software(VideoCodec::Hevc)
        .expect("Kvazaar ships in the LGPL build");
    let dir = scratch("hevc");
    let destination = dir.join("short.mp4");
    let target = LoudnessTarget {
        integrated: -16.0,
        true_peak: -1.0,
    };
    ffmpeg
        .render(
            &short_plan(),
            &vertical(encoder),
            Some(target),
            &destination,
            &(),
        )
        .unwrap();
    let info = ffmpeg.probe(&destination).unwrap();
    let video = info.video.unwrap();
    assert_eq!(
        (video.codec.as_str(), video.width, video.height),
        ("hevc", 360, 640)
    );
    assert!(close(info.duration, 3.5, 0.1), "{:?}", info.duration);
    let loudness = ffmpeg.measure_loudness(&destination, &()).unwrap();
    assert!(
        (loudness.integrated - target.integrated).abs() <= 1.0,
        "integrated {} LUFS",
        loudness.integrated
    );
}

#[test]
fn measures_the_mix_before_rendering() {
    let ffmpeg = ffmpeg();
    let mix = ffmpeg.measure_mix_loudness(&short_plan(), &()).unwrap();
    assert!(!mix.is_silent());
    assert!(mix.integrated > -40.0 && mix.integrated < -5.0, "{mix:?}");
    let mut quieter = short_plan();
    for track in &mut quieter.audio {
        track.gain_db -= 6.0;
    }
    let lower = ffmpeg.measure_mix_loudness(&quieter, &()).unwrap();
    assert!(
        ((mix.integrated - lower.integrated) - 6.0).abs() < 0.5,
        "{mix:?} {lower:?}"
    );
}

#[test]
fn a_silent_plan_renders_as_it_is_with_a_loudness_target() {
    let ffmpeg = ffmpeg();
    let mut plan = short_plan();
    plan.audio.clear();
    let mix = ffmpeg.measure_mix_loudness(&plan, &()).unwrap();
    assert!(mix.is_silent(), "{mix:?}");
    let dir = scratch("silent");
    let destination = dir.join("silent.mp4");
    ffmpeg
        .render(
            &plan,
            &vertical(VideoEncoder::OpenH264),
            Some(TARGET),
            &destination,
            &(),
        )
        .unwrap();
    let loudness = ffmpeg.measure_loudness(&destination, &()).unwrap();
    assert!(loudness.is_silent(), "{loudness:?}");
}

/// 4 s of music over black: what the mix tests render.
fn music_plan() -> RenderPlan {
    RenderPlan {
        video: vec![VideoClip {
            source: ClipSource::Black,
            start: Duration::ZERO,
            duration: secs(4.0),
            framing: Framing::Fit,
            transition: None,
            motion: None,
            depth: None,
            slowed: None,
            offset: std::time::Duration::ZERO,
            last_frame: None,
            finish: Finish::None,
        }],
        audio: vec![AudioTrack {
            clips: vec![AudioClip {
                source: fixture("music-4s.mp3"),
                start: Duration::ZERO,
                duration: secs(4.0),
                at: Duration::ZERO,
                gain_db: 0.0,
                fade_in: Duration::ZERO,
                fade_out: Duration::ZERO,
                skipped: Duration::ZERO,
                clocked: false,
            }],
            gain_db: 0.0,
            duck: None,
        }],
        captions: None,
        skipped: Duration::ZERO,
        credits: Vec::new(),
        extras: Default::default(),
    }
}

/// The level of a rendered file's sound from `from` for `length` seconds,
/// in dBFS (RMS of the mono downmix).
fn level(ffmpeg: &Ffmpeg, path: &Path, from: f64, length: f64) -> f64 {
    let output = std::process::Command::new(ffmpeg.ffmpeg_path())
        .args([
            "-v",
            "error",
            "-ss",
            &format!("{from}"),
            "-t",
            &format!("{length}"),
        ])
        .arg("-i")
        .arg(path)
        .args(["-vn", "-f", "f32le", "-ac", "1", "-ar", "48000", "pipe:1"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let samples: Vec<f32> = output
        .stdout
        .as_chunks::<4>()
        .0
        .iter()
        .map(|bytes| f32::from_le_bytes(*bytes))
        .collect();
    assert!(!samples.is_empty());
    let power = samples.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / samples.len() as f64;
    10.0 * power.max(1e-12).log10()
}

/// 10 s of black that flashes white at 4 s and at 8 s, for 0.2 s, and
/// sounds as it does. Its sound starts 2 s late and has a gap from 6 to 7 s:
/// a file whose sound read from its first sample is out of time.
fn flashing_film(ffmpeg: &Ffmpeg, name: &str) -> PathBuf {
    let path = scratch(name).join("film.mkv");
    let flash = "between(mod(t,4),0,0.2)*gte(t,4)";
    // In one graph: an input's sound would be counted again from its first
    // sample.
    let made = std::process::Command::new(ffmpeg.ffmpeg_path())
        .args(["-v", "error", "-y", "-filter_complex"])
        .arg(format!(
            "color=black:s=320x180:r=25:d=10,drawbox=t=fill:c=white:enable='{flash}'[v];\
             aevalsrc='0.5*sin(2*PI*1000*t)*{flash}':s=48000:d=10,asetnsamples=480,\
             aselect='gte(t,2)*not(between(t,6,7))'[a]"
        ))
        .args(["-map", "[v]", "-map", "[a]"])
        .args(["-c:v", "libopenh264", "-b:v", "500k", "-c:a", "pcm_s16le"])
        .arg(&path)
        .status()
        .unwrap();
    assert!(made.success());
    path
}

/// Where a rendered file turns white, and where it starts to sound.
fn flashes_and_beeps(ffmpeg: &Ffmpeg, path: &Path) -> (Vec<f64>, Vec<f64>) {
    let read = |args: &[&str]| {
        let output = std::process::Command::new(ffmpeg.ffmpeg_path())
            .args(["-v", "error", "-i"])
            .arg(path)
            .args(args)
            .arg("pipe:1")
            .output()
            .unwrap();
        assert!(output.status.success());
        output.stdout
    };
    let starts = |on: Vec<bool>, rate: f64| -> Vec<f64> {
        (0..on.len())
            .filter(|&at| on[at] && (at == 0 || !on[at - 1]))
            .map(|at| at as f64 / rate)
            .collect()
    };
    let picture = read(&["-vf", "fps=30,scale=1:1,format=gray", "-f", "rawvideo"]);
    let sound = read(&["-vn", "-ac", "1", "-ar", "48000", "-f", "f32le"]);
    // Loud in any of 5 ms.
    let loud = (sound.as_chunks::<4>().0.chunks(240))
        .map(|part| part.iter().any(|s| f32::from_le_bytes(*s).abs() > 0.05))
        .collect();
    (
        starts(picture.iter().map(|luma| *luma > 128).collect(), 30.0),
        starts(loud, 200.0),
    )
}

/// `clips` of `film` after a second of black, with their own sound: where
/// each starts in the file and how long it plays.
fn heard_plan(film: &Path, clips: &[(f64, f64)]) -> RenderPlan {
    let mut plan = music_plan();
    plan.video[0].duration = secs(1.0);
    plan.audio[0].clips.clear();
    let mut at = 1.0;
    for &(start, duration) in clips {
        plan.video.push(VideoClip {
            source: ClipSource::Piece(film.into()),
            start: secs(start),
            duration: secs(duration),
            framing: Framing::Crop { x: 0.5, y: 0.5 },
            ..plan.video[0].clone()
        });
        plan.audio[0].clips.push(AudioClip {
            source: film.into(),
            start: secs(start),
            duration: secs(duration),
            at: secs(at),
            gain_db: 0.0,
            fade_in: secs(0.005),
            fade_out: secs(0.005),
            skipped: Duration::ZERO,
            clocked: true,
        });
        at += duration;
    }
    plan
}

/// An excerpt's own sound (#752) is heard within a frame of its picture,
/// however its file keeps time and however the cut splits it.
#[test]
fn an_excerpts_sound_is_heard_with_its_picture() {
    let ffmpeg = ffmpeg();
    let film = flashing_film(&ffmpeg, "flashing-film");
    let proxy = scratch("flashing-film-proxy").join("proxy.mkv");
    ffmpeg
        .build_proxy(&film, &proxy, ProxySettings::DEFAULT, &())
        .unwrap();
    // Each with where it flashes on the timeline.
    type Case<'a> = (&'a str, &'a [(f64, f64)], &'a [f64]);
    let cases: [Case; 4] = [
        // From before its sound starts, over the gap.
        ("whole", &[(1.0, 8.5)], &[4.0, 8.0]),
        ("split", &[(1.0, 2.5), (3.5, 4.0), (7.5, 2.0)], &[4.0, 8.0]),
        ("from inside the gap", &[(6.5, 3.0)], &[2.5]),
        ("moved about", &[(7.5, 1.5), (3.0, 2.0)], &[1.5, 3.5]),
    ];
    for (name, clips, expected) in cases {
        let plan = heard_plan(&film, clips);
        let file = scratch("heard-excerpt").join("out.mp4");
        render_audio(&ffmpeg, &plan, &file);
        let (flashes, beeps) = flashes_and_beeps(&ffmpeg, &file);
        assert_eq!(flashes.len(), expected.len(), "{name}: {flashes:?}");
        assert_eq!(beeps.len(), expected.len(), "{name}: {beeps:?}");
        for ((flash, beep), at) in flashes.iter().zip(&beeps).zip(expected) {
            assert!((flash - at).abs() < 0.045, "{name}: {flashes:?}");
            assert!(
                (flash - beep).abs() < 0.045,
                "{name}: {flashes:?} {beeps:?}"
            );
        }
        // The preview shows the proxy's picture with the file's own sound.
        let mut preview = plan.clone();
        for clip in &mut preview.video {
            clip.source = ClipSource::Piece(proxy.clone());
        }
        render_audio(&ffmpeg, &preview, &file);
        let (shown, _) = flashes_and_beeps(&ffmpeg, &file);
        assert_eq!(shown.len(), expected.len(), "{name}: {shown:?}");
        for (flash, beep) in shown.iter().zip(&beeps) {
            assert!((flash - beep).abs() < 0.045, "{name}: {shown:?} {beeps:?}");
        }
        // The preview plays the same mix, from wherever the playhead is.
        let from = expected[0] - 0.6;
        let mut heard = Vec::new();
        let stream = ffmpeg.preview_audio(&plan, secs(from)).unwrap();
        while let Some(samples) = stream.next_chunk() {
            heard.extend(samples);
        }
        let first = heard.iter().position(|s| s.abs() > 0.05).unwrap() / 2;
        let first = first as f64 / 48_000.0;
        assert!((first - 0.6).abs() < 0.02, "{name}: {first}");
    }
}

/// A stretch the file has no sound in is silence, alone in the mix or not.
#[test]
fn an_excerpt_from_where_its_file_is_silent_renders() {
    let ffmpeg = ffmpeg();
    let film = flashing_film(&ffmpeg, "flashing-film-silent");
    let file = scratch("silent-excerpt").join("out.mp4");
    for clips in [&[(0.0, 1.5)][..], &[(0.0, 1.5), (3.5, 1.0)]] {
        let plan = heard_plan(&film, clips);
        render_audio(&ffmpeg, &plan, &file);
        let (_, beeps) = flashes_and_beeps(&ffmpeg, &file);
        assert_eq!(beeps.len(), clips.len() - 1, "{beeps:?}");
        let length = ffmpeg.probe(&file).unwrap().duration;
        assert!(close(length, plan.duration().as_secs_f64(), 0.05));
    }
}

fn render_audio(ffmpeg: &Ffmpeg, plan: &RenderPlan, destination: &Path) {
    ffmpeg
        .render(
            plan,
            &vertical(VideoEncoder::OpenH264),
            None,
            destination,
            &(),
        )
        .unwrap();
}

#[test]
fn a_ducked_render_is_quieter_by_the_depth_only_where_it_dips() {
    let ffmpeg = ffmpeg();
    let dir = scratch("duck");
    let plain = dir.join("plain.mp4");
    let ducked = dir.join("ducked.mp4");
    render_audio(&ffmpeg, &music_plan(), &plain);
    let mut plan = music_plan();
    plan.audio[0].duck = Some(Duck {
        depth_db: 12.0,
        dips: vec![Dip {
            start: 1.35,
            full: 1.5,
            release: 2.5,
            end: 3.0,
        }],
    });
    render_audio(&ffmpeg, &plan, &ducked);

    let difference = |from: f64, length: f64| {
        level(&ffmpeg, &plain, from, length) - level(&ffmpeg, &ducked, from, length)
    };
    let before = difference(0.2, 1.0);
    let under = difference(1.6, 0.8);
    let after = difference(3.1, 0.8);
    assert!(
        before.abs() < 0.5,
        "untouched before the dip: {before:.2} dB"
    );
    assert!(
        (under - 12.0).abs() < 1.0,
        "down by the depth: {under:.2} dB"
    );
    assert!(after.abs() < 0.5, "back up after it: {after:.2} dB");
    // Ramps, not steps: half way down the release it is about half as low.
    let ramp = difference(2.7, 0.1);
    assert!(ramp > 3.0 && ramp < 9.0, "on the way back up: {ramp:.2} dB");
}

#[test]
fn rendered_fades_rise_from_and_fall_to_silence() {
    let ffmpeg = ffmpeg();
    let dir = scratch("fades");
    let plain = dir.join("plain.mp4");
    let faded = dir.join("faded.mp4");
    render_audio(&ffmpeg, &music_plan(), &plain);
    let mut plan = music_plan();
    let clip = &mut plan.audio[0].clips[0];
    clip.fade_in = secs(1.0);
    clip.fade_out = secs(1.0);
    render_audio(&ffmpeg, &plan, &faded);

    let difference = |from: f64, length: f64| {
        level(&ffmpeg, &plain, from, length) - level(&ffmpeg, &faded, from, length)
    };
    assert!(difference(0.0, 0.1) > 15.0, "starts from silence");
    assert!(difference(1.5, 1.0).abs() < 0.5, "full level between");
    assert!(difference(3.9, 0.1) > 15.0, "ends in silence");
    // Half way in, about -6 dB.
    let half = difference(0.45, 0.1);
    assert!(half > 4.0 && half < 8.0, "half way in: {half:.2} dB");
}

#[test]
fn cancelling_a_render_leaves_no_file() {
    let dir = scratch("cancel");
    let destination = dir.join("short.mp4");
    let recorder = Recorder::default();
    recorder.stop.set(true);
    let error = ffmpeg()
        .render(
            &short_plan(),
            &vertical(VideoEncoder::OpenH264),
            None,
            &destination,
            &recorder,
        )
        .unwrap_err();
    assert!(matches!(error, MediaError::Cancelled), "{error}");
    assert!(std::fs::read_dir(&dir).unwrap().next().is_none());
}

#[test]
fn previews_the_timeline_from_the_playhead() {
    let size = FrameSize::new(180, 320);
    let stream = ffmpeg()
        .preview(&short_plan(), secs(1.0), size, (30, 1))
        .unwrap();
    let first = stream.next_frame().unwrap();
    assert_eq!(first.at, secs(1.0));
    assert_eq!(first.bgra.len(), size.bgra_len());
    let rest = stream.count();
    // 2.5 s of timeline left at 30 fps.
    assert!((73..=76).contains(&(rest + 1)), "{} frames", rest + 1);
}

#[test]
fn a_still_proxy_is_a_small_jpeg_of_the_image() {
    let ffmpeg = ffmpeg();
    let dir = scratch("still-proxy");
    let destination = dir.join("proxy-still.jpg");
    ffmpeg
        .build_still_proxy(&fixture("still-640x360.png"), &destination, 180)
        .unwrap();
    let video = ffmpeg.probe(&destination).unwrap().video.unwrap();
    assert_eq!(
        (video.codec.as_str(), video.width, video.height),
        ("mjpeg", 320, 180)
    );
    assert!(!dir.join("proxy-still.partial.jpg").exists());
}

/// A rough cut: a still, a clip asked to run longer than it is (2 s of
/// clip for 3 s), and a stretch with nothing to show.
fn rough_cut_plan() -> RenderPlan {
    RenderPlan {
        video: vec![
            VideoClip {
                source: ClipSource::Still(fixture("still-640x360.png")),
                start: Duration::ZERO,
                duration: secs(1.0),
                framing: Framing::Fit,
                transition: None,
                motion: None,
                depth: None,
                slowed: None,
                offset: std::time::Duration::ZERO,
                last_frame: None,
                finish: Finish::None,
            },
            VideoClip {
                source: ClipSource::Video(fixture("clip-b.mp4")),
                start: Duration::ZERO,
                duration: secs(3.0),
                framing: Framing::Fit,
                transition: None,
                motion: None,
                depth: None,
                slowed: None,
                offset: std::time::Duration::ZERO,
                last_frame: None,
                finish: Finish::None,
            },
            VideoClip {
                source: ClipSource::Black,
                start: Duration::ZERO,
                duration: secs(0.5),
                framing: Framing::Fit,
                transition: None,
                motion: None,
                depth: None,
                slowed: None,
                offset: std::time::Duration::ZERO,
                last_frame: None,
                finish: Finish::None,
            },
        ],
        audio: vec![AudioTrack {
            clips: vec![AudioClip {
                source: fixture("voice-3s.mp3"),
                start: Duration::ZERO,
                duration: secs(3.0),
                at: Duration::ZERO,
                gain_db: 0.0,
                fade_in: Duration::ZERO,
                fade_out: Duration::ZERO,
                skipped: Duration::ZERO,
                clocked: false,
            }],
            gain_db: 0.0,
            duck: None,
        }],
        captions: None,
        skipped: Duration::ZERO,
        credits: Vec::new(),
        extras: Default::default(),
    }
}

#[test]
fn preview_holds_a_short_clip_and_keeps_every_frame_in_time() {
    let size = FrameSize::new(160, 90);
    let stream = ffmpeg()
        .preview(&rough_cut_plan(), Duration::ZERO, size, (30, 1))
        .unwrap();
    let frames: Vec<_> = stream.collect();
    // 1 s + 3 s + 0.5 s at 30 fps, exactly: a clip that ends early holds
    // its last frame instead of pulling the rest of the cut forward.
    assert_eq!(frames.len(), 135);
    let last = frames.last().unwrap();
    assert!(last.bgra.chunks(4).all(|pixel| pixel[..3] == [0, 0, 0]));
    let held = &frames[100];
    assert!(held.bgra.chunks(4).any(|pixel| pixel[..3] != [0, 0, 0]));
}

#[test]
fn preview_audio_streams_the_mix_from_the_playhead() {
    let stream = ffmpeg()
        .preview_audio(&rough_cut_plan(), secs(2.5))
        .unwrap();
    assert_eq!((stream.channels, stream.sample_rate), (2, 48_000));
    let mut samples = 0u64;
    let mut loudest = 0.0f32;
    while let Some(chunk) = stream.next_chunk() {
        assert_eq!(chunk.len() % 2, 0);
        samples += chunk.len() as u64;
        loudest = chunk.iter().fold(loudest, |peak, s| peak.max(s.abs()));
    }
    // The 4.5 s cut from 2.5 s on: 2 s of stereo at 48 kHz.
    assert!(
        close(stream.duration_of(samples), 2.0, 0.03),
        "{samples} samples"
    );
    assert!(loudest > 0.01, "the voice is heard");
}

/// Two seconds of black with one caption from 0.5 s to 1.5 s.
fn captioned_plan(style: CaptionStyle) -> RenderPlan {
    RenderPlan {
        video: vec![VideoClip {
            source: ClipSource::Black,
            start: Duration::ZERO,
            duration: secs(2.0),
            framing: Framing::Fit,
            transition: None,
            motion: None,
            depth: None,
            slowed: None,
            offset: std::time::Duration::ZERO,
            last_frame: None,
            finish: Finish::None,
        }],
        audio: Vec::new(),
        captions: Some(CaptionTrack {
            style,
            highlight: CaptionHighlight::Off,
            lines: vec![CaptionLine {
                text: "The keeper {lit} the lamp".into(),
                under: None,
                at: secs(0.5),
                duration: secs(1.0),
                words: Vec::new(),
                middle: None,
            }],
        }),
        skipped: Duration::ZERO,
        credits: Vec::new(),
        extras: Default::default(),
    }
}

/// How many pixels of a frame are bright: caption letters on black.
fn bright_pixels(bgra: &[u8]) -> usize {
    bgra.chunks(4)
        .filter(|pixel| pixel[..3].iter().any(|channel| *channel > 160))
        .count()
}

#[test]
fn renders_captions_burned_in_while_they_show() {
    let ffmpeg = ffmpeg();
    let dir = scratch("captions");
    for style in CaptionStyle::ALL {
        let destination = dir.join(format!("{style}.mp4"));
        let output = vertical(VideoEncoder::OpenH264);
        ffmpeg
            .render(&captioned_plan(style), &output, None, &destination, &())
            .unwrap_or_else(|error| panic!("{style}: {error}"));
        let frame = |at: f64| {
            ffmpeg
                .frame_at(&destination, secs(at), output.size)
                .unwrap()
        };
        assert_eq!(bright_pixels(&frame(0.2).bgra), 0, "{style}: before");
        let shown = bright_pixels(&frame(1.0).bgra);
        assert!(shown > 200, "{style}: {shown} bright pixels");
        assert_eq!(bright_pixels(&frame(1.8).bgra), 0, "{style}: after");
    }
    // The other language is drawn too, under it.
    let output = vertical(VideoEncoder::OpenH264);
    let bright = |under: Option<&str>| {
        let mut plan = captioned_plan(CaptionStyle::Clean);
        plan.captions.as_mut().unwrap().lines[0].under = under.map(str::to_owned);
        let destination = dir.join("two-languages.mp4");
        ffmpeg
            .render(&plan, &output, None, &destination, &())
            .unwrap();
        bright_pixels(
            &ffmpeg
                .frame_at(&destination, secs(1.0), output.size)
                .unwrap()
                .bgra,
        )
    };
    assert!(bright(Some("O faroleiro acendeu a luz")) > bright(None) * 5 / 4);
    let mut hidden = captioned_plan(CaptionStyle::Clean);
    hidden.captions = None;
    let destination = dir.join("none.mp4");
    let output = vertical(VideoEncoder::OpenH264);
    ffmpeg
        .render(&hidden, &output, None, &destination, &())
        .unwrap();
    let frame = ffmpeg
        .frame_at(&destination, secs(1.0), output.size)
        .unwrap();
    assert_eq!(bright_pixels(&frame.bgra), 0, "captions off");
}

/// The share of the frame's height at which its bright pixels end.
fn letters_end(bgra: &[u8], size: FrameSize) -> f64 {
    let last = bgra
        .chunks(4)
        .rposition(|pixel| pixel[..3].iter().any(|channel| *channel > 160))
        .expect("letters");
    (last / size.width as usize) as f64 / f64::from(size.height)
}

/// Over the lower quarter of a vertical video the networks draw their own
/// text (#783); a wide one keeps its captions near the bottom. The preview
/// shows what the file has.
#[test]
fn captions_clear_the_bottom_of_a_vertical_video_in_the_preview_and_the_file() {
    let ffmpeg = ffmpeg();
    let dir = scratch("caption-place");
    let wide = Output {
        size: FrameSize::new(640, 360),
        ..vertical(VideoEncoder::OpenH264)
    };
    for style in [CaptionStyle::Clean, CaptionStyle::Boxed] {
        let plan = captioned_plan(style);
        for (output, preview, ends) in [
            (
                vertical(VideoEncoder::OpenH264),
                FrameSize::new(304, 540),
                0.70..0.76,
            ),
            (wide, FrameSize::new(960, 540), 0.88..0.94),
        ] {
            let file = dir.join(format!("{style}-{}.mp4", output.size.width));
            ffmpeg.render(&plan, &output, None, &file, &()).unwrap();
            let rendered = ffmpeg.frame_at(&file, secs(1.0), output.size).unwrap();
            let rendered = letters_end(&rendered.bgra, output.size);
            assert!(ends.contains(&rendered), "{style}: {rendered}");
            let shown = ffmpeg
                .preview(&plan, secs(1.0), preview, (30, 1))
                .unwrap()
                .next()
                .unwrap();
            let shown = letters_end(&shown.bgra, preview);
            assert!(
                (shown - rendered).abs() < 0.01,
                "{style}: {shown} {rendered}"
            );
        }
    }
}

/// The first and the last row of a frame with bright letters, as shares of
/// its height, and how far right they reach, as a share of its width.
fn letters(bgra: &[u8], size: FrameSize) -> (f64, f64, f64) {
    let width = size.width as usize;
    let bright: Vec<usize> = bgra
        .chunks(4)
        .enumerate()
        .filter(|(_, pixel)| pixel[..3].iter().any(|channel| *channel > 160))
        .map(|(at, _)| at)
        .collect();
    let row = |at: usize| (at / width) as f64 / f64::from(size.height);
    let right = bright.iter().map(|at| at % width).max().expect("letters");
    (
        row(bright[0]),
        row(bright[bright.len() - 1]),
        right as f64 / width as f64,
    )
}

/// The opening line of a narrated video (#863) at its longest, over captions
/// of two lines in every style: neither is drawn over the other, and in 9:16
/// it stays under what the networks write at the top and above the column of
/// buttons on their right.
#[test]
fn an_opening_line_keeps_clear_of_the_captions_in_every_style() {
    let ffmpeg = ffmpeg();
    let dir = scratch("opening-line");
    // Capitals, the widest it gets: 90 letters.
    let line = "NOBODY IN THE CONTROL ROOM HEARD THE PROBE CALL HOME \
                AGAIN AFTER THAT MARCH NIGHT OF 1969";
    assert!((85..=90).contains(&line.chars().count()));
    let opening = CreditText {
        lines: vec![line.into()],
        at: Duration::ZERO,
        duration: secs(2.0),
        place: CreditPlace::OpeningAlone,
    };
    let upright = vertical(VideoEncoder::OpenH264);
    let wide = Output {
        size: FrameSize::new(640, 360),
        ..upright
    };
    for style in [
        CaptionStyle::Clean,
        CaptionStyle::Boxed,
        CaptionStyle::Punch,
    ] {
        for output in [&upright, &wide] {
            let size = output.size;
            let frame = |name: &str, captions: bool, opens: bool| {
                let mut plan = captioned_plan(style);
                if captions {
                    let lines = &mut plan.captions.as_mut().unwrap().lines;
                    lines[0].text = "The keeper went up to light the lamp at dusk".into();
                } else {
                    plan.captions = None;
                }
                plan.credits.extend(opens.then(|| opening.clone()));
                let file = dir.join(format!("{style}-{}-{name}.mp4", size.width));
                ffmpeg.render(&plan, output, None, &file, &()).unwrap();
                ffmpeg.frame_at(&file, secs(1.0), size).unwrap().bgra
            };
            let captions = frame("captions", true, false);
            let alone = frame("opening", false, true);
            let both = frame("both", true, true);
            let (caption_top, _, _) = letters(&captions, size);
            let (top, bottom, _) = letters(&alone, size);
            println!("{style} {size:?}: {top:.3} to {bottom:.3}, captions from {caption_top:.3}");
            assert!(
                bottom + 0.02 < caption_top,
                "{style} {size:?}: ends at {bottom}, captions from {caption_top}"
            );
            if size == upright.size {
                assert!(top > 0.13, "{style}: starts at {top}");
                assert!(bottom < 0.45, "{style}: ends at {bottom}");
            }
            // Together, each is whole.
            let (sum, shown) = (
                bright_pixels(&captions) + bright_pixels(&alone),
                bright_pixels(&both),
            );
            assert!(
                shown.abs_diff(sum) < sum / 50,
                "{style} {size:?}: {shown} of {sum}"
            );
        }
    }
}

#[test]
fn a_caption_can_sit_on_the_line_between_two_pictures() {
    let ffmpeg = ffmpeg();
    let dir = scratch("caption-between");
    let output = vertical(VideoEncoder::OpenH264);
    for style in [CaptionStyle::Clean, CaptionStyle::Boxed] {
        let mut plan = captioned_plan(style);
        for line in &mut plan.captions.as_mut().unwrap().lines {
            line.middle = Some(0.4);
        }
        let file = dir.join(format!("{style}.mp4"));
        ffmpeg.render(&plan, &output, None, &file, &()).unwrap();
        let rendered = ffmpeg.frame_at(&file, secs(1.0), output.size).unwrap();
        let rendered = letters_end(&rendered.bgra, output.size);
        // Half a line under it.
        assert!((0.4..0.46).contains(&rendered), "{style}: {rendered}");
        let size = FrameSize::new(304, 540);
        let shown = (ffmpeg.preview(&plan, secs(1.0), size, (30, 1)).unwrap())
            .next()
            .unwrap();
        let shown = letters_end(&shown.bgra, size);
        assert!(
            (shown - rendered).abs() < 0.01,
            "{style}: {shown} {rendered}"
        );
    }
}

/// Bright pixels in the frame's top-left quarter and in the rest.
fn bright_by_quarter(bgra: &[u8], size: FrameSize) -> (usize, usize) {
    let width = size.width as usize;
    let height = size.height as usize;
    let mut corner = 0;
    let mut rest = 0;
    for (index, pixel) in bgra.chunks(4).enumerate() {
        if !pixel[..3].iter().any(|channel| *channel > 160) {
            continue;
        }
        let (x, y) = (index % width, index / width);
        if x < width / 2 && y < height / 4 {
            corner += 1;
        } else {
            rest += 1;
        }
    }
    (corner, rest)
}

#[test]
fn renders_the_credits_card_and_a_corner_credit_while_they_show() {
    let ffmpeg = ffmpeg();
    let dir = scratch("credits");
    let output = vertical(VideoEncoder::OpenH264);
    let mut plan = captioned_plan(CaptionStyle::Clean);
    plan.captions = None;
    plan.credits = vec![
        CreditText {
            lines: vec!["Credits:".into(), "Launch · NASA · changed".into()],
            at: secs(0.2),
            duration: secs(0.6),
            place: CreditPlace::Corner,
        },
        CreditText {
            lines: vec![
                "Credits:".into(),
                "Launch · NASA".into(),
                "No endorsement implied.".into(),
            ],
            at: secs(1.0),
            duration: secs(0.8),
            place: CreditPlace::Page,
        },
    ];
    let destination = dir.join("credits.mp4");
    ffmpeg
        .render(&plan, &output, None, &destination, &())
        .unwrap();
    let frame = |at: f64| {
        let frame = ffmpeg
            .frame_at(&destination, secs(at), output.size)
            .unwrap();
        bright_by_quarter(&frame.bgra, output.size)
    };
    let (corner, rest) = frame(0.5);
    assert!(corner > 50 && rest == 0, "corner: {corner}, rest: {rest}");
    assert_eq!(frame(0.9), (0, 0), "between");
    let (corner, rest) = frame(1.4);
    assert!(corner + rest > 200, "the card's page: {corner} + {rest}");
    assert_eq!(frame(1.9), (0, 0), "after");

    // Started from a later point, the credits keep their place in time.
    let stream = ffmpeg
        .preview(&plan, secs(1.0), output.size, (30, 1))
        .unwrap();
    let frames: Vec<_> = stream.collect();
    let (corner, rest) = bright_by_quarter(&frames[10].bgra, output.size);
    assert!(corner + rest > 200, "preview at 1.33 s: {corner} + {rest}");

    // Captions and a corner credit at once: two scripts, one filter chain.
    let mut both = captioned_plan(CaptionStyle::Clean);
    both.credits = vec![CreditText {
        lines: vec!["Launch · NASA".into()],
        at: secs(0.5),
        duration: secs(1.0),
        place: CreditPlace::Corner,
    }];
    let destination = dir.join("both.mp4");
    ffmpeg
        .render(&both, &output, None, &destination, &())
        .unwrap();
    let frame = ffmpeg
        .frame_at(&destination, secs(1.0), output.size)
        .unwrap();
    let (corner, rest) = bright_by_quarter(&frame.bgra, output.size);
    assert!(
        corner > 20 && rest > 200,
        "corner: {corner}, captions: {rest}"
    );
}

#[test]
fn the_preview_shows_captions_from_the_playhead() {
    let size = FrameSize::new(304, 540);
    let stream = ffmpeg()
        .preview(
            &captioned_plan(CaptionStyle::Punch),
            secs(1.0),
            size,
            (30, 1),
        )
        .unwrap();
    let frames: Vec<_> = stream.collect();
    assert_eq!(frames.len(), 30);
    assert!(bright_pixels(&frames[0].bgra) > 100, "at 1.0 s");
    assert_eq!(bright_pixels(&frames[20].bgra), 0, "at 1.67 s");
}

/// Two seconds of black with "Lamp glow" from 0.5 s to 1.5 s in `style`,
/// "Lamp" lit in yellow from 0.5 s, "glow" from 1 s.
fn highlighted_plan(style: CaptionStyle) -> RenderPlan {
    let mut plan = captioned_plan(style);
    plan.captions = Some(CaptionTrack {
        style,
        highlight: CaptionHighlight::Yellow,
        lines: vec![CaptionLine {
            text: "Lamp glow".into(),
            under: None,
            at: secs(0.5),
            duration: secs(1.0),
            words: vec![secs(0.5), secs(1.0)],
            middle: None,
        }],
    });
    plan
}

/// Where a frame's yellow letters and its white letters sit: how many of
/// each and their mean column.
fn lit_and_white(bgra: &[u8], width: usize) -> ((usize, f64), (usize, f64)) {
    let (mut yellow, mut white) = ((0, 0.0), (0, 0.0));
    for (index, pixel) in bgra.chunks(4).enumerate() {
        let (blue, green, red) = (pixel[0], pixel[1], pixel[2]);
        let column = (index % width) as f64;
        if red > 180 && green > 150 && blue < 110 {
            yellow = (yellow.0 + 1, yellow.1 + column);
        } else if red > 200 && green > 200 && blue > 200 {
            white = (white.0 + 1, white.1 + column);
        }
    }
    let mean = |(count, sum): (usize, f64)| (count, sum / count.max(1) as f64);
    (mean(yellow), mean(white))
}

/// Whether the lit (yellow) word sits left of the white one, or right.
fn lit_side(bgra: &[u8], width: usize) -> Option<&'static str> {
    let ((yellow, lit), (white, unlit)) = lit_and_white(bgra, width);
    if yellow < 20 || white < 20 {
        return None;
    }
    Some(if lit < unlit { "left" } else { "right" })
}

#[test]
fn renders_the_spoken_word_lit_in_every_style() {
    let ffmpeg = ffmpeg();
    let dir = scratch("highlight");
    for style in CaptionStyle::ALL {
        let destination = dir.join(format!("{style}.mp4"));
        let output = vertical(VideoEncoder::OpenH264);
        ffmpeg
            .render(&highlighted_plan(style), &output, None, &destination, &())
            .unwrap_or_else(|error| panic!("{style}: {error}"));
        let side = |at: f64| {
            let frame = ffmpeg
                .frame_at(&destination, secs(at), output.size)
                .unwrap();
            lit_side(&frame.bgra, output.size.width as usize)
        };
        // "Lamp" lit, then "glow"; the other word white.
        assert_eq!(side(0.75), Some("left"), "{style} at 0.75 s");
        assert_eq!(side(1.25), Some("right"), "{style} at 1.25 s");
        assert_eq!(side(1.75), None, "{style} after");
    }
}

#[test]
fn the_preview_lights_the_spoken_word_as_the_render_does() {
    let size = FrameSize::new(304, 540);
    let stream = ffmpeg()
        .preview(
            &highlighted_plan(CaptionStyle::Clean),
            secs(0.6),
            size,
            (30, 1),
        )
        .unwrap();
    let frames: Vec<_> = stream.collect();
    // 0.7 s and 1.3 s.
    assert_eq!(lit_side(&frames[3].bgra, 304), Some("left"));
    assert_eq!(lit_side(&frames[21].bgra, 304), Some("right"));
}

/// The band of `bands-320x180.png` a column falls in: red, green or blue,
/// `None` within a few pixels of where two meet.
fn band_at(column: f64) -> Option<usize> {
    const EDGES: [f64; 2] = [107.0, 213.0];
    if EDGES.iter().any(|edge| (column - edge).abs() < 4.0) {
        return None;
    }
    Some(EDGES.iter().filter(|edge| column > **edge).count())
}

/// Which of red, green and blue a BGRA pixel is, if it is clearly one.
fn colour_of(pixel: &[u8]) -> Option<usize> {
    let (blue, green, red) = (pixel[0], pixel[1], pixel[2]);
    [red, green, blue]
        .iter()
        .position(|channel| *channel > 160)
        .filter(|_| [red, green, blue].iter().filter(|c| **c > 80).count() == 1)
}

#[test]
fn renders_each_clip_through_its_crop_window_at_the_output_size() {
    use bardo_domain::{AspectRatio, CropPosition, PictureSize, crop_window};

    let positions = [0, 250, 500, 1_000];
    let mut video: Vec<VideoClip> = positions
        .iter()
        .map(|&x| {
            let (x, y) = CropPosition::new(x, 500).fractions();
            VideoClip {
                source: ClipSource::Still(fixture("bands-320x180.png")),
                start: Duration::ZERO,
                duration: secs(0.5),
                framing: Framing::Crop { x, y },
                transition: None,
                motion: None,
                depth: None,
                slowed: None,
                offset: std::time::Duration::ZERO,
                last_frame: None,
                finish: Finish::None,
            }
        })
        .collect();
    video.push(VideoClip {
        source: ClipSource::Still(fixture("bands-320x180.png")),
        start: Duration::ZERO,
        duration: secs(0.5),
        framing: Framing::Fit,
        transition: None,
        motion: None,
        depth: None,
        slowed: None,
        offset: std::time::Duration::ZERO,
        last_frame: None,
        finish: Finish::None,
    });
    let plan = RenderPlan {
        video,
        audio: Vec::new(),
        captions: None,
        skipped: Duration::ZERO,
        credits: Vec::new(),
        extras: Default::default(),
    };
    let ffmpeg = ffmpeg();
    let destination = scratch("framing").join("framed.mp4");
    let output = vertical(VideoEncoder::OpenH264);
    ffmpeg
        .render(&plan, &output, None, &destination, &())
        .unwrap();
    let video = ffmpeg.probe(&destination).unwrap().video.unwrap();
    assert_eq!((video.width, video.height), (360, 640));

    let size = output.size;
    let pixel = |frame: &[u8], x: u32, y: u32| {
        let at = ((y * size.width + x) * 4) as usize;
        frame[at..at + 4].to_vec()
    };
    for (index, &x) in positions.iter().enumerate() {
        // What the domain says the window is; the picture must match it.
        let window = crop_window(
            PictureSize::new(320, 180),
            AspectRatio::Vertical,
            CropPosition::new(x, 500),
        );
        let frame = ffmpeg
            .frame_at(&destination, secs(index as f64 * 0.5 + 0.25), size)
            .unwrap();
        for fraction in [0.05, 0.25, 0.5, 0.75, 0.95] {
            let column = (fraction * f64::from(size.width)) as u32;
            let source = f64::from(window.x) + fraction * f64::from(window.width);
            let Some(expected) = band_at(source) else {
                continue;
            };
            let found = pixel(&frame.bgra, column, size.height / 2);
            assert_eq!(
                colour_of(&found),
                Some(expected),
                "crop at {x}: column {column} (source {source:.0}) is {found:?}"
            );
        }
    }

    // Fit: the whole picture across the middle, black above and below.
    let frame = ffmpeg.frame_at(&destination, secs(2.25), size).unwrap();
    let middle = size.height / 2;
    let across: Vec<Option<usize>> = [0.15, 0.5, 0.85]
        .iter()
        .map(|fraction| colour_of(&pixel(&frame.bgra, (fraction * 360.0) as u32, middle)))
        .collect();
    assert_eq!(across, [Some(0), Some(1), Some(2)]);
    for row in [20, size.height - 20] {
        assert!(
            pixel(&frame.bgra, size.width / 2, row)[..3]
                .iter()
                .all(|channel| *channel < 30),
            "bars at row {row}"
        );
    }
}

/// The bands still for a second, then black for a second, joined by
/// `kind` over half a second centered on the cut.
fn transition_plan(kind: TransitionKind) -> RenderPlan {
    RenderPlan {
        video: vec![
            VideoClip {
                source: ClipSource::Still(fixture("still-640x360.png")),
                start: Duration::ZERO,
                duration: secs(1.0),
                framing: Framing::Fit,
                transition: None,
                motion: None,
                depth: None,
                slowed: None,
                offset: std::time::Duration::ZERO,
                last_frame: None,
                finish: Finish::None,
            },
            VideoClip {
                source: ClipSource::Black,
                start: Duration::ZERO,
                duration: secs(1.0),
                framing: Framing::Fit,
                transition: Some(Transition {
                    kind,
                    before: secs(0.25),
                    after: secs(0.25),
                }),
                motion: None,
                depth: None,
                slowed: None,
                offset: std::time::Duration::ZERO,
                last_frame: None,
                finish: Finish::None,
            },
        ],
        audio: Vec::new(),
        captions: None,
        skipped: Duration::ZERO,
        credits: Vec::new(),
        extras: Default::default(),
    }
}

/// How bright a frame is on average, 0 to 255.
fn brightness(bgra: &[u8]) -> f64 {
    let sum: u64 = bgra
        .chunks(4)
        .map(|pixel| pixel[..3].iter().map(|&c| u64::from(c)).sum::<u64>())
        .sum();
    sum as f64 / (bgra.len() / 4 * 3) as f64
}

fn preview_frames(plan: &RenderPlan, from: Duration) -> Vec<f64> {
    ffmpeg()
        .preview(plan, from, FrameSize::new(160, 90), (30, 1))
        .unwrap()
        .map(|frame| brightness(&frame.bgra))
        .collect()
}

#[test]
fn a_crossfade_blends_the_clips_around_the_cut_and_keeps_the_length() {
    let frames = preview_frames(&transition_plan(TransitionKind::Crossfade), Duration::ZERO);
    assert_eq!(frames.len(), 60, "the cut stays where it was");
    let still = frames[10];
    assert!(still > 20.0, "{still}");
    // Untouched before the crossfade (0.75 s) and black after it (1.25 s).
    assert!((frames[21] - still).abs() < 1.0, "{frames:?}");
    assert!(frames[40] < 1.0, "{frames:?}");
    // Half way at the cut, fading all along.
    assert!((frames[30] - still / 2.0).abs() < still / 8.0, "{frames:?}");
    assert!(
        frames[24..37]
            .windows(2)
            .all(|pair| pair[1] <= pair[0] + 0.5)
    );
}

#[test]
fn a_preview_starting_inside_a_transition_plays_it_on_from_there() {
    let plan = transition_plan(TransitionKind::Crossfade);
    let whole = preview_frames(&plan, Duration::ZERO);
    let from_cut = preview_frames(&plan, secs(1.0));
    assert_eq!(from_cut.len(), 30);
    for (later, frame) in from_cut.iter().zip(&whole[30..]).take(8) {
        assert!((later - frame).abs() < 1.0, "{from_cut:?} {whole:?}");
    }
}

#[test]
fn every_transition_kind_renders_through_xfade() {
    for kind in TransitionKind::ALL {
        let frames = preview_frames(&transition_plan(kind), Duration::ZERO);
        assert_eq!(frames.len(), 60, "{kind}");
        assert!(frames[59] < 1.0, "{kind} ends on black");
        let still = frames[10];
        let middle = frames[30];
        if kind == TransitionKind::FadeWhite {
            assert!(middle > still, "{kind} goes through white: {frames:?}");
        } else {
            assert!(
                middle < still - 1.0,
                "{kind} is under way at the cut: {frames:?}"
            );
        }
    }
}

#[test]
fn a_clip_without_picture_before_its_start_holds_its_first_frame_into_a_transition() {
    let mut plan = transition_plan(TransitionKind::Crossfade);
    plan.video.swap(0, 1);
    plan.video[1].transition = plan.video[0].transition.take();
    plan.video[1] = VideoClip {
        source: ClipSource::Video(fixture("clip-b.mp4")),
        ..plan.video[1].clone()
    };
    let output = vertical(VideoEncoder::OpenH264);
    let dir = scratch("transition-render");
    let destination = dir.join("out.mp4");
    ffmpeg()
        .render(&plan, &output, None, &destination, &Recorder::default())
        .unwrap();
    let info = ffmpeg().probe(&destination).unwrap();
    assert!(close(info.duration, 2.0, 0.05), "{:?}", info.duration);
}

/// The bands still for two seconds, the view panning right across them at
/// 1.25× over the whole clip.
fn panning_plan() -> RenderPlan {
    RenderPlan {
        video: vec![VideoClip {
            source: ClipSource::Still(fixture("bands-320x180.png")),
            start: Duration::ZERO,
            duration: secs(2.0),
            framing: Framing::Fit,
            transition: None,
            motion: Some(Motion {
                from: View {
                    zoom: 1.25,
                    x: 0.0,
                    y: 0.5,
                },
                to: View {
                    zoom: 1.25,
                    x: 1.0,
                    y: 0.5,
                },
                length: secs(2.0),
                elapsed: Duration::ZERO,
            }),
            depth: None,
            slowed: None,
            offset: std::time::Duration::ZERO,
            last_frame: None,
            finish: Finish::None,
        }],
        audio: Vec::new(),
        captions: None,
        skipped: Duration::ZERO,
        credits: Vec::new(),
        extras: Default::default(),
    }
}

const PAN_SIZE: FrameSize = FrameSize::new(320, 180);

/// Where the edge between the red and green bands is across the middle
/// row of a frame, to a fraction of a pixel: where the brightness (luma,
/// which 4:2:0 keeps for every pixel) crosses half way.
fn red_green_edge(bgra: &[u8]) -> f64 {
    let row = (PAN_SIZE.height / 2 * PAN_SIZE.width * 4) as usize;
    let green = |x: u32| {
        let pixel = &bgra[row + x as usize * 4..];
        0.114 * f64::from(pixel[0]) + 0.587 * f64::from(pixel[1]) + 0.299 * f64::from(pixel[2])
    };
    // Red at the left edge and green at 160 all along the pan.
    let (low, high) = (green(5), green(160));
    let half = (low + high) / 2.0;
    let x = (1..PAN_SIZE.width)
        .find(|&x| green(x) >= half)
        .expect("an edge");
    let (before, after) = (green(x - 1), green(x));
    f64::from(x - 1) + (half - before) / (after - before) - 0.5
}

fn pan_edges(plan: &RenderPlan, from: Duration) -> Vec<f64> {
    ffmpeg()
        .preview(plan, from, PAN_SIZE, (30, 1))
        .unwrap()
        .map(|frame| red_green_edge(&frame.bgra))
        .collect()
}

#[test]
fn a_moving_still_pans_at_an_even_pace_across_its_picture() {
    let edges = pan_edges(&panning_plan(), Duration::ZERO);
    assert_eq!(edges.len(), 60, "the clip keeps its length");
    // The edge is 107 pixels into the picture; the view, 256 wide, moves
    // from 0 to 64 and is drawn 1.25× larger.
    let expected = |frame: usize| (107.0 - 64.0 * frame as f64 / 59.0) * 1.25;
    for (frame, edge) in edges.iter().enumerate() {
        assert!(
            (edge - expected(frame)).abs() < 1.0,
            "frame {frame}: {edge:.2}, not {:.2}; {edges:?}",
            expected(frame)
        );
    }
    // Every step about as long as the next: no frame stands still and
    // none jumps.
    let step = (edges[0] - edges[59]) / 59.0;
    for pair in edges.windows(2) {
        let moved = pair[0] - pair[1];
        assert!(
            (moved - step).abs() < 0.6,
            "a step of {moved:.2} where {step:.2} is even: {edges:?}"
        );
    }
}

#[test]
fn a_moving_still_zooms_in_smoothly_about_its_middle() {
    let mut plan = panning_plan();
    plan.video[0].motion = Some(Motion {
        from: View {
            zoom: 1.0,
            x: 0.5,
            y: 0.5,
        },
        to: View {
            zoom: 1.25,
            x: 0.5,
            y: 0.5,
        },
        length: secs(2.0),
        elapsed: Duration::ZERO,
    });
    let edges = pan_edges(&plan, Duration::ZERO);
    assert_eq!(edges.len(), 60);
    // The edge, 107 pixels in, moves away from the middle (160) as the
    // zoom grows by the same ratio each frame.
    let expected = |frame: usize| 160.0 - 53.0 * 1.25_f64.powf(frame as f64 / 59.0);
    for (frame, edge) in edges.iter().enumerate() {
        assert!(
            (edge - expected(frame)).abs() < 1.0,
            "frame {frame}: {edge:.2}, not {:.2}; {edges:?}",
            expected(frame)
        );
    }
    for (frame, pair) in edges.windows(2).enumerate() {
        let (moved, step) = (pair[0] - pair[1], expected(frame) - expected(frame + 1));
        assert!(
            (moved - step).abs() < 0.6,
            "frame {frame}: a step of {moved:.2} where {step:.2} is even: {edges:?}"
        );
    }
}

#[test]
fn a_preview_from_inside_a_moving_still_shows_the_same_frames() {
    let plan = panning_plan();
    let whole = pan_edges(&plan, Duration::ZERO);
    let later = pan_edges(&plan, secs(1.0));
    assert_eq!(later.len(), 30);
    for (later, frame) in later.iter().zip(&whole[30..]) {
        assert!((later - frame).abs() < 0.05, "{later} {frame}");
    }
}

/// A depth picture of the bands' shape, as near as `near` all over.
fn even_depth(dir: &Path, near: u8) -> PathBuf {
    let path = dir.join(format!("depth-{near}.png"));
    let depth = bardo_domain::StillDepth {
        width: 160,
        height: 90,
        near: vec![near; 160 * 90],
    };
    std::fs::write(&path, bardo_media::depth_png(&depth).unwrap()).unwrap();
    path
}

#[test]
fn what_is_far_lags_evenly_behind_the_pan_and_what_is_near_keeps_with_it() {
    let dir = scratch("depth-pan");
    let mut plan = panning_plan();
    let flat = pan_edges(&plan, Duration::ZERO);
    plan.video[0].depth = Some(even_depth(&dir, 255));
    let near = pan_edges(&plan, Duration::ZERO);
    assert_eq!(near.len(), 60, "the clip keeps its length");
    for (near, flat) in near.iter().zip(&flat) {
        assert!((near - flat).abs() < 0.05, "{near} {flat}");
    }
    // Far away it lags by 4% of half the frame at the end, 6.4 pixels, and
    // by its share on the way.
    plan.video[0].depth = Some(even_depth(&dir, 0));
    let far = pan_edges(&plan, Duration::ZERO);
    for (frame, (far, flat)) in far.iter().zip(&flat).enumerate() {
        let lag = 6.4 * frame as f64 / 59.0;
        assert!(
            (far - flat - lag).abs() < 0.8,
            "frame {frame}: {far:.2} after {flat:.2}, not {lag:.2}"
        );
    }
    // A preview from inside it, and one from past the end of its move.
    let later = pan_edges(&plan, secs(1.0));
    assert_eq!(later.len(), 30);
    for (later, frame) in later.iter().zip(&far[30..]) {
        assert!((later - frame).abs() < 0.8, "{later} {frame}");
    }
    if let Some(motion) = &mut plan.video[0].motion {
        motion.elapsed = secs(5.0);
    }
    let held = pan_edges(&plan, Duration::ZERO);
    assert!((held[0] - far[59]).abs() < 0.5 && held[0] == held[59]);
}

#[test]
fn a_moving_still_renders_into_a_video_of_its_length() {
    let mut plan = panning_plan();
    plan.video[0].framing = Framing::Crop { x: 0.5, y: 0.5 };
    // The graph reads the picture by name: quotes, brackets, separators
    // and a pattern-like percent sign stay part of it.
    let dir = scratch("motion-render");
    let picture = dir.join("it's [scene], 1; 100%d.png");
    std::fs::copy(fixture("bands-320x180.png"), &picture).unwrap();
    plan.video[0].source = ClipSource::Still(picture);
    let destination = dir.join("out.mp4");
    ffmpeg()
        .render(
            &plan,
            &vertical(VideoEncoder::OpenH264),
            None,
            &destination,
            &(),
        )
        .unwrap();
    let info = ffmpeg().probe(&destination).unwrap();
    assert!(close(info.duration, 2.0, 0.05), "{:?}", info.duration);
}

#[test]
fn a_slowed_clip_plays_over_its_whole_length_and_repeats_no_frame() {
    // The two second pan as a video, then played over 2.8 seconds: as far
    // as a stretched clip is slowed.
    let dir = scratch("slowed");
    let pan = dir.join("pan.mp4");
    let output = Output {
        size: PAN_SIZE,
        video_bitrate: 4_000_000,
        ..vertical(VideoEncoder::OpenH264)
    };
    ffmpeg()
        .render(&panning_plan(), &output, None, &pan, &())
        .unwrap();
    let played = |slowed: Option<Slowed>| RenderPlan {
        video: vec![VideoClip {
            source: ClipSource::Video(pan.clone()),
            start: Duration::ZERO,
            duration: secs(2.8),
            framing: Framing::Fit,
            transition: None,
            motion: None,
            depth: None,
            slowed,
            offset: std::time::Duration::ZERO,
            last_frame: None,
            finish: Finish::None,
        }],
        audio: Vec::new(),
        captions: None,
        skipped: Duration::ZERO,
        credits: Vec::new(),
        extras: Default::default(),
    };
    let frames = |plan: &RenderPlan, from: Duration| -> Vec<Vec<u8>> {
        ffmpeg()
            .preview(plan, from, PAN_SIZE, (30, 1))
            .unwrap()
            .map(|frame| frame.bgra)
            .collect()
    };
    let slowed = played(Some(Slowed {
        recorded: secs(2.0),
        played: secs(2.8),
    }));
    let slow = frames(&slowed, Duration::ZERO);
    assert_eq!(slow.len(), 84, "as long as it plays");
    // The pan of `a_moving_still_pans_at_an_even_pace_across_its_picture`,
    // each of its 60 frames lasting 1.4 of the output's: it ends when
    // the clip does instead of holding its last frame.
    let expected = |frame: usize| {
        let source = (frame as f64 / 1.4).min(59.0);
        (107.0 - 64.0 * source / 59.0) * 1.25
    };
    let edges: Vec<f64> = slow.iter().map(|frame| red_green_edge(frame)).collect();
    for (frame, edge) in edges.iter().enumerate() {
        assert!(
            (edge - expected(frame)).abs() < 2.0,
            "frame {frame}: {edge:.2}, not {:.2}; {edges:?}",
            expected(frame)
        );
    }
    // Every frame is its own picture, blended from the two around it:
    // repeating one every few frames is what makes slow motion stutter.
    for (frame, pair) in slow[..83].windows(2).enumerate() {
        assert!(pair[0] != pair[1], "frame {frame} shows twice");
    }

    // From the playhead it plays on from the same picture.
    let later = frames(&slowed, secs(1.4));
    assert_eq!(later.len(), 42);
    let from_middle = red_green_edge(&later[0]);
    assert!(
        (from_middle - edges[42]).abs() < 1.5,
        "{from_middle:.2}, not {:.2}",
        edges[42]
    );

    // Played as it was made, the clip is over after 2 seconds and holds
    // its last frame for the rest.
    let plain = frames(&played(None), Duration::ZERO);
    assert_eq!(plain.len(), 84);
    assert!((red_green_edge(&plain[30]) - expected(42)).abs() < 2.0);
    assert!(plain[62..].windows(2).all(|pair| pair[0] == pair[1]));
}

#[test]
fn a_slowed_clip_crossfades_with_stills_and_plain_clips() {
    // A slowed clip's frames must reach a transition in the same time
    // base as its neighbours', or ffmpeg refuses the graph.
    let dir = scratch("slowed-transitions");
    let pan = dir.join("pan.mp4");
    let output = Output {
        size: PAN_SIZE,
        video_bitrate: 4_000_000,
        ..vertical(VideoEncoder::OpenH264)
    };
    ffmpeg()
        .render(&panning_plan(), &output, None, &pan, &())
        .unwrap();
    let crossfade = Some(Transition {
        kind: TransitionKind::Crossfade,
        before: secs(0.25),
        after: secs(0.25),
    });
    let slowed = Some(Slowed {
        recorded: secs(2.0),
        played: secs(2.6),
    });
    let clip = |source: ClipSource, start: f64, duration: f64| VideoClip {
        source,
        start: secs(start),
        duration: secs(duration),
        framing: Framing::Fit,
        transition: None,
        motion: None,
        depth: None,
        slowed: None,
        offset: std::time::Duration::ZERO,
        last_frame: None,
        finish: Finish::None,
    };
    let plan = RenderPlan {
        video: vec![
            clip(ClipSource::Still(fixture("bands-320x180.png")), 0.0, 1.0),
            VideoClip {
                slowed,
                transition: crossfade,
                ..clip(ClipSource::Video(pan.clone()), 0.0, 2.0)
            },
            VideoClip {
                transition: crossfade,
                ..clip(ClipSource::Video(pan.clone()), 0.5, 1.0)
            },
            VideoClip {
                transition: crossfade,
                ..panning_plan().video.remove(0)
            },
            // Slowed, cut in the middle of its file and after a plain cut.
            VideoClip {
                slowed,
                ..clip(ClipSource::Video(pan.clone()), 0.65, 1.3)
            },
            VideoClip {
                transition: crossfade,
                ..clip(ClipSource::Black, 0.0, 0.5)
            },
        ],
        audio: Vec::new(),
        captions: None,
        skipped: Duration::ZERO,
        credits: Vec::new(),
        extras: Default::default(),
    };
    for rate in [(30, 1), (30_000, 1_001)] {
        let frames = ffmpeg()
            .preview(&plan, Duration::ZERO, PAN_SIZE, rate)
            .unwrap();
        let expected =
            (plan.duration().as_secs_f64() * f64::from(rate.0) / f64::from(rate.1)).round() as i64;
        let count = frames.count() as i64;
        assert!(
            (count - expected).abs() <= 3,
            "{count} frames at {rate:?}, not {expected}"
        );
    }
    let rendered = dir.join("cut.mp4");
    ffmpeg()
        .render(&plan, &output, None, &rendered, &())
        .unwrap();
    let info = ffmpeg().probe(&rendered).unwrap();
    assert!(
        close(info.duration, plan.duration().as_secs_f64(), 0.1),
        "{:?}",
        info.duration
    );
}

/// The thumbnail's pixels, RGB.
fn thumbnail_pixels(ffmpeg: &Ffmpeg, path: &Path) -> Vec<u8> {
    let output = std::process::Command::new(ffmpeg.ffmpeg_path())
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(path)
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"])
        .output()
        .unwrap();
    assert_eq!(output.stdout.len(), 1280 * 720 * 3);
    output.stdout
}

fn pixel(pixels: &[u8], x: u32, y: u32) -> [u8; 3] {
    let at = ((y * 1280 + x) * 3) as usize;
    [pixels[at], pixels[at + 1], pixels[at + 2]]
}

#[test]
fn a_thumbnail_covers_the_frame_and_draws_its_text() {
    let ffmpeg = ffmpeg();
    let dir = scratch("thumbnail");
    // A plain blue picture, so the letters stand out.
    let blue = dir.join("blue.png");
    let made = std::process::Command::new(ffmpeg.ffmpeg_path())
        .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
        .arg("color=c=0x204060:s=640x360")
        .args(["-frames:v", "1"])
        .arg(&blue)
        .status()
        .unwrap();
    assert!(made.success());
    let plain = dir.join("plain.jpg");
    let spec = ThumbnailSpec {
        background: blue,
        text: String::new(),
        placement: bardo_domain::TextPlacement::TopLeft,
        look: bardo_domain::ThumbnailLook::Bold,
    };
    ffmpeg.compose_thumbnail(&spec, &plain).unwrap();
    let bytes = std::fs::read(&plain).unwrap();
    assert_eq!(bardo_domain::image_dimensions(&bytes), Some((1280, 720)));
    assert!(bytes.len() as u64 <= bardo_domain::MAX_THUMBNAIL_BYTES);
    assert!(!dir.join("plain.partial.jpg").exists());

    // A tall picture is cropped, not squeezed or barred.
    let bands = dir.join("bands.jpg");
    ffmpeg
        .compose_thumbnail(
            &ThumbnailSpec {
                background: fixture("bands-320x180.png"),
                ..spec.clone()
            },
            &bands,
        )
        .unwrap();
    assert_eq!(
        bardo_domain::image_dimensions(&std::fs::read(&bands).unwrap()),
        Some((1280, 720))
    );

    // Yellow letters in the top-left corner, none in the bottom-right.
    let texted = dir.join("texted.jpg");
    ffmpeg
        .compose_thumbnail(
            &ThumbnailSpec {
                text: "LOST".into(),
                look: bardo_domain::ThumbnailLook::Yellow,
                ..spec.clone()
            },
            &texted,
        )
        .unwrap();
    let (texted, plain) = (
        thumbnail_pixels(&ffmpeg, &texted),
        thumbnail_pixels(&ffmpeg, &plain),
    );
    let yellowish = |[r, g, b]: [u8; 3]| r > 200 && g > 160 && b < 120;
    let lit = |pixels: &[u8]| {
        (60..230)
            .step_by(4)
            .any(|y| (60..420).step_by(4).any(|x| yellowish(pixel(pixels, x, y))))
    };
    assert!(lit(&texted), "no yellow letters top left");
    assert!(!lit(&plain), "the picture itself is yellow there");
    // Away from the text, the picture is the same.
    let corner = pixel(&texted, 1200, 680);
    let bare = pixel(&plain, 1200, 680);
    assert!(
        corner.iter().zip(bare).all(|(a, b)| a.abs_diff(b) <= 6),
        "{corner:?} vs {bare:?}"
    );
}

#[test]
fn a_picture_too_large_is_kept_as_a_jpeg_of_the_same_size() {
    let ffmpeg = ffmpeg();
    let dir = scratch("fit-picture");
    // Noise compresses badly, as a detailed drawing does.
    let noisy = dir.join("noisy.png");
    let made = std::process::Command::new(ffmpeg.ffmpeg_path())
        .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
        .arg("nullsrc=s=848x1264,geq=lum='random(1)*255':cb=128:cr=128")
        .args(["-frames:v", "1"])
        .arg(&noisy)
        .status()
        .unwrap();
    assert!(made.success());
    let png = std::fs::metadata(&noisy).unwrap().len();
    let limit = png / 2;
    let fitted = dir.join("look.jpg");
    ffmpeg.fit_picture(&noisy, &fitted, limit).unwrap();
    let bytes = std::fs::read(&fitted).unwrap();
    assert!(bytes.starts_with(&[0xFF, 0xD8, 0xFF]), "a JPEG");
    assert!((bytes.len() as u64) <= limit, "{} > {limit}", bytes.len());
    assert_eq!(bardo_domain::image_dimensions(&bytes), Some((848, 1264)));
    assert!(!dir.join("look.partial.jpg").exists());

    // A limit no quality reaches is an error, and leaves nothing behind.
    let tiny = dir.join("tiny.jpg");
    assert!(ffmpeg.fit_picture(&noisy, &tiny, 100).is_err());
    assert!(!tiny.exists());
    assert!(!dir.join("tiny.partial.jpg").exists());
}

#[test]
fn a_fitted_picture_carries_no_exif() {
    let ffmpeg = ffmpeg();
    let dir = scratch("fit-exif");
    let plain = dir.join("plain.jpg");
    let made = std::process::Command::new(ffmpeg.ffmpeg_path())
        .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
        .arg("color=c=orange:s=400x600")
        .args(["-frames:v", "1"])
        .arg(&plain)
        .status()
        .unwrap();
    assert!(made.success());
    // A photo's EXIF segment right after the JPEG's start: turned a quarter
    // (orientation 6), with a directory of its place.
    let mut exif = b"Exif\0\0MM\0*\0\0\0\x08\0\x02\
        \x01\x12\0\x03\0\0\0\x01\0\x06\0\0\
        \x88\x25\0\x04\0\0\0\x01\0\0\0\x26\0\0\0\0\
        \0\x01\0\x02\0\x05\0\0\0\x01\0\0\0\x38\0\0\0\0\
        \0\0\0\x30\0\0\0\x01"
        .to_vec();
    let length = (exif.len() + 2) as u16;
    let mut photo = vec![0xFF, 0xD8, 0xFF, 0xE1];
    photo.extend(length.to_be_bytes());
    photo.append(&mut exif);
    photo.extend(&std::fs::read(&plain).unwrap()[2..]);
    let tagged = dir.join("photo.jpg");
    std::fs::write(&tagged, &photo).unwrap();

    let sent = dir.join("sent.jpg");
    ffmpeg.fit_picture(&tagged, &sent, 10_000_000).unwrap();
    let bytes = std::fs::read(&sent).unwrap();
    assert_eq!(
        bardo_domain::image_dimensions(&bytes),
        Some((600, 400)),
        "turned as the photo is seen"
    );
    let has = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    assert!(!has(b"Exif"), "no EXIF segment");
}

#[test]
fn a_transparent_picture_is_fitted_over_white() {
    let ffmpeg = ffmpeg();
    let dir = scratch("fit-transparent");
    let cutout = dir.join("cutout.png");
    // Black hidden under what is transparent, and a red middle.
    let made = std::process::Command::new(ffmpeg.ffmpeg_path())
        .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
        .arg("color=c=black@0:s=120x120,format=rgba,drawbox=40:40:40:40:red:t=fill:replace=1")
        .args(["-frames:v", "1"])
        .arg(&cutout)
        .status()
        .unwrap();
    assert!(made.success());
    let fitted = dir.join("fitted.jpg");
    ffmpeg.fit_picture(&cutout, &fitted, 10_000_000).unwrap();
    let raw = std::process::Command::new(ffmpeg.ffmpeg_path())
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(&fitted)
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .unwrap()
        .stdout;
    let at = |x: usize, y: usize| &raw[(y * 120 + x) * 3..][..3];
    assert!(at(5, 5).iter().all(|&c| c > 245), "{:?}", at(5, 5));
    let middle = at(60, 60);
    assert!(middle[0] > 200 && middle[1] < 60, "{middle:?}");
}

#[test]
fn a_frame_of_a_video_is_taken_as_a_jpeg() {
    let ffmpeg = ffmpeg();
    let dir = scratch("frame-picture");
    let source = fixture("clip-a.mp4");
    let info = ffmpeg.probe(&source).unwrap();
    let video = info.video.unwrap();
    let frame = dir.join("frame.jpg");
    ffmpeg
        .frame_picture(&source, info.duration / 2, &frame, 5_000_000)
        .unwrap();
    let bytes = std::fs::read(&frame).unwrap();
    assert!(bytes.starts_with(&[0xFF, 0xD8, 0xFF]), "a JPEG");
    assert_eq!(
        bardo_domain::image_dimensions(&bytes),
        Some((video.width, video.height))
    );
    assert!(!dir.join("frame.partial.jpg").exists());
}

#[test]
fn a_bridges_ends_are_taken_as_jpegs_of_one_shape() {
    let ffmpeg = ffmpeg();
    let dir = scratch("bridge-frame");
    let source = fixture("clip-a.mp4");
    let info = ffmpeg.probe(&source).unwrap();
    let video = info.video.unwrap();
    let first = dir.join("first.jpg");
    ffmpeg
        .bridge_frame(&source, Some(info.duration / 2), None, &first, 5_000_000)
        .unwrap();
    let first = std::fs::read(&first).unwrap();
    let (width, height) = bardo_domain::image_dimensions(&first).unwrap();
    assert_eq!((width, height), (video.width / 2 * 2, video.height / 2 * 2));
    // A still of another shape, cut to the first one's from the middle.
    let still = dir.join("still.png");
    let made = std::process::Command::new(ffmpeg.ffmpeg_path())
        .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
        .arg("color=c=orange:s=400x700")
        .args(["-frames:v", "1"])
        .arg(&still)
        .status()
        .unwrap();
    assert!(made.success());
    let last = dir.join("last.jpg");
    ffmpeg
        .bridge_frame(&still, None, Some((width, height)), &last, 5_000_000)
        .unwrap();
    let last = std::fs::read(&last).unwrap();
    assert!(last.starts_with(&[0xFF, 0xD8, 0xFF]), "a JPEG");
    assert_eq!(bardo_domain::image_dimensions(&last), Some((width, height)));
}

#[test]
fn a_mark_is_a_small_png_that_stays_see_through() {
    let ffmpeg = ffmpeg();
    let dir = scratch("mark");
    // Red on the left half, nothing on the right.
    let logo = |name: &str, width: u32, height: u32| {
        let path = dir.join(name);
        image::RgbaImage::from_fn(width, height, |x, _| {
            image::Rgba([200, 0, 0, if x < width / 2 { 255 } else { 0 }])
        })
        .save(&path)
        .unwrap();
        path
    };
    let small = dir.join("small.png");
    ffmpeg
        .small_png(&logo("wide.png", 1200, 300), 512, &small)
        .unwrap();
    let kept = image::open(&small).unwrap().to_rgba8();
    assert_eq!(kept.dimensions(), (512, 128));
    assert_eq!(kept.get_pixel(20, 60)[3], 255);
    assert_eq!(kept.get_pixel(500, 60)[3], 0);

    // A smaller one keeps its size, and what is no picture leaves nothing.
    ffmpeg
        .small_png(&logo("tiny.png", 40, 30), 512, &small)
        .unwrap();
    assert_eq!(image::image_dimensions(&small).unwrap(), (40, 30));
    let text = dir.join("notes.png");
    std::fs::write(&text, "not a picture").unwrap();
    let none = dir.join("none.png");
    assert!(ffmpeg.small_png(&text, 512, &none).is_err());
    assert!(!none.exists());
}

#[test]
fn a_board_still_is_a_small_jpeg_of_the_frame_never_scaled_up() {
    let ffmpeg = ffmpeg();
    let dir = scratch("board-still");
    // A 1280 × 720 video, as a reference video often is.
    let source = dir.join("wide.mp4");
    let made = std::process::Command::new(ffmpeg.ffmpeg_path())
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
        ])
        .arg("testsrc=size=1280x720:rate=10:duration=3")
        .args(["-pix_fmt", "yuv420p"])
        .arg(&source)
        .status()
        .unwrap();
    assert!(made.success());
    let still = dir.join("still.jpg");
    ffmpeg
        .board_still(&source, secs(1.5), 360, &still, 200 * 1024)
        .unwrap();
    let bytes = std::fs::read(&still).unwrap();
    assert!(bytes.starts_with(&[0xFF, 0xD8, 0xFF]), "a JPEG");
    assert!(bytes.len() as u64 <= 200 * 1024);
    assert_eq!(bardo_domain::image_dimensions(&bytes), Some((640, 360)));

    // A smaller one keeps its size.
    let small = dir.join("small.jpg");
    let info = ffmpeg.probe(&fixture("clip-a.mp4")).unwrap().video.unwrap();
    ffmpeg
        .board_still(&fixture("clip-a.mp4"), secs(0.5), 4000, &small, 5_000_000)
        .unwrap();
    let (width, height) = bardo_domain::image_dimensions(&std::fs::read(&small).unwrap()).unwrap();
    assert_eq!(height, info.height);
    assert!(width.abs_diff(info.width) <= 1);
}

#[test]
fn speech_read_as_wav_is_encoded_into_mp3_parts_that_join() {
    let ffmpeg = ffmpeg();
    let dir = scratch("encode-speech");
    // What Gemini answers: 24 kHz, mono, 16-bit WAV.
    let wav = dir.join("part.wav");
    let output = std::process::Command::new(ffmpeg.ffmpeg_path())
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("sine=frequency=440:sample_rate=24000:duration=1.5")
        .args(["-ac", "1", "-c:a", "pcm_s16le"])
        .arg(&wav)
        .output()
        .unwrap();
    assert!(output.status.success());
    let mp3 = dir.join("part.mp3");
    ffmpeg.encode_speech(&wav, &mp3).unwrap();
    let bytes = std::fs::read(&mp3).unwrap();
    assert!(!bytes.starts_with(b"ID3"), "no tag");
    let frames = bardo_media::mp3::frames(&bytes).unwrap();
    assert!(
        close(frames.duration(), 1.5, 0.1),
        "{:?}",
        frames.duration()
    );
    let probed = ffmpeg.probe(&mp3).unwrap().audio.unwrap();
    assert_eq!(
        (probed.codec.as_str(), probed.sample_rate, probed.channels),
        ("mp3", bardo_media::ffmpeg::SOUND_RATE, 1)
    );
    // Two parts join as ElevenLabs' do.
    let joined = bardo_media::mp3::join(&[&bytes, &bytes]).unwrap();
    assert!(close(joined.duration, 3.0, 0.2), "{:?}", joined.duration);
    assert!(!dir.join("part.partial.mp3").exists());

    // A file without sound is refused.
    assert!(
        ffmpeg
            .encode_speech(&fixture("still-640x360.png"), &dir.join("still.mp3"))
            .is_err()
    );
}

#[test]
fn a_recordings_sound_is_extracted_as_mono_wav_at_cd_rate() {
    let ffmpeg = ffmpeg();
    let dir = scratch("extract-sound");
    let sound = dir.join("capture.audio.wav");
    let recorder = Recorder::default();
    ffmpeg
        .extract_sound(&fixture("clip-a.mp4"), &sound, &recorder)
        .unwrap();
    let bytes = std::fs::read(&sound).unwrap();
    let info = bardo_media::audio::probe(&bytes).unwrap();
    assert_eq!(info.format, bardo_media::AudioFormat::Wav);
    let clip = ffmpeg.probe(&fixture("clip-a.mp4")).unwrap();
    assert!(close(info.duration, clip.duration.as_secs_f64(), 0.05));
    let probed = ffmpeg.probe(&sound).unwrap();
    let audio = probed.audio.unwrap();
    assert_eq!(
        (audio.codec.as_str(), audio.sample_rate, audio.channels),
        ("pcm_s16le", bardo_media::ffmpeg::SOUND_RATE, 1)
    );
    assert!(probed.video.is_none(), "no picture goes with it");
    assert!(!dir.join("capture.audio.partial.wav").exists());

    // A file without sound is refused before ffmpeg writes anything.
    let silent = dir.join("still.wav");
    assert!(
        ffmpeg
            .extract_sound(&fixture("still-640x360.png"), &silent, &())
            .is_err()
    );
    assert!(!silent.exists());
}

/// A voice of `seconds` that is silent but for a 400 ms tone at `beep`.
fn beep_voice(ffmpeg: &Ffmpeg, destination: &Path, seconds: f64, beep: f64) {
    let output = std::process::Command::new(ffmpeg.ffmpeg_path())
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!(
            "sine=frequency=880:sample_rate=44100:duration={seconds},\
             volume=enable='not(between(t,{beep},{}))':volume=0",
            beep + 0.4
        ))
        .args(["-c:a", "libmp3lame", "-b:a", "128k"])
        .arg(destination)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn control_output(size: (u32, u32), fps_milli: u32, length: Duration) -> ControlOutput {
    ControlOutput {
        size,
        fps_milli,
        encoder: VideoEncoder::OpenH264,
        bitrate: bardo_domain::control_bitrate(length),
        keyframe_interval: fps_milli.div_ceil(1000) * 2,
    }
}

#[test]
fn a_thirty_second_1080p_control_video_of_noise_stays_under_100_mb_with_its_voice() {
    let ffmpeg = ffmpeg();
    let dir = scratch("control-size");
    let voice = dir.join("voice.mp3");
    beep_voice(&ffmpeg, &voice, 32.0, 10.0);
    let length = secs(30.0);
    let output = control_output((1920, 1080), 30_000, length);
    let destination = dir.join("control.mp4");
    let cut = VoiceCut {
        path: voice,
        from: secs(1.0),
        length,
    };
    let mut sink = ffmpeg.control_writer(&destination, &output, &cut).unwrap();
    // Noise is the hardest picture to compress: a few frames of it, in
    // turn, so the encoder never sees two alike in a row.
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let noise: Vec<Vec<u8>> = (0..3)
        .map(|_| {
            (0..1920 * 1080)
                .flat_map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    let [r, g, b, ..] = seed.to_le_bytes();
                    [r, g, b, 255]
                })
                .collect()
        })
        .collect();
    for index in 0..900 {
        sink.write(&noise[index % noise.len()]).unwrap();
    }
    assert!(!destination.exists(), "only once finished");
    sink.finish().unwrap();

    let bytes = std::fs::metadata(&destination).unwrap().len();
    assert!(
        bytes < bardo_domain::MAX_CONTROL_BYTES,
        "{bytes} bytes for 30 s of noise"
    );
    let info = ffmpeg.probe(&destination).unwrap();
    let video = info.video.expect("a picture");
    assert_eq!((video.width, video.height), (1920, 1080));
    assert!(info.audio.is_some(), "with its voice");
    assert!(close(info.duration, 30.0, 0.1), "{:?}", info.duration);
}

#[test]
fn a_control_videos_voice_stays_in_sync_with_its_frames() {
    let ffmpeg = ffmpeg();
    let dir = scratch("control-sync");
    let voice = dir.join("voice.mp3");
    // The tone at 6 s of the narration; the take starts at 2 s, so it is
    // heard 4 s in, where the one white frame is.
    beep_voice(&ffmpeg, &voice, 10.0, 6.0);
    let length = secs(6.0);
    let output = control_output((320, 180), 25_000, length);
    let destination = dir.join("control.mp4");
    let cut = VoiceCut {
        path: voice,
        from: secs(2.0),
        length,
    };
    let mut sink = ffmpeg.control_writer(&destination, &output, &cut).unwrap();
    for index in 0..150 {
        let shade = if index == 100 { 255 } else { 0 };
        sink.write(&[shade, shade, shade, 255].repeat(320 * 180))
            .unwrap();
    }
    sink.finish().unwrap();

    assert!(level(&ffmpeg, &destination, 4.05, 0.3) > -30.0, "the tone");
    assert!(level(&ffmpeg, &destination, 2.0, 1.5) < -60.0, "silence");
    let mut frames = ffmpeg
        .video_frames(&destination, secs(0.0), length, 25_000, (320, 180))
        .unwrap();
    let mut white = Vec::new();
    let mut index = 0;
    while let Some(frame) = frames.next_frame().unwrap() {
        if frame.rgb[3 * (90 * 320 + 160)] > 128 {
            white.push(index);
        }
        index += 1;
    }
    assert_eq!(index, 150);
    assert_eq!(white, [100], "the white frame stays at 4 s");
}

#[test]
fn a_recording_is_cut_scaled_and_voiced() {
    let ffmpeg = ffmpeg();
    let dir = scratch("control-cut");
    let voice = dir.join("voice.mp3");
    beep_voice(&ffmpeg, &voice, 4.0, 1.5);
    let length = secs(1.5);
    let output = control_output((320, 180), 30_000, length);
    let destination = dir.join("take.mp4");
    let cut = VoiceCut {
        path: voice,
        from: secs(0.5),
        length,
    };
    let recorder = Recorder::default();
    ffmpeg
        .cut_recording(
            &fixture("clip-a.mp4"),
            &output,
            &cut,
            &destination,
            &recorder,
        )
        .unwrap();
    let info = ffmpeg.probe(&destination).unwrap();
    let video = info.video.expect("a picture");
    assert_eq!((video.width, video.height), (320, 180));
    assert!(close(info.duration, 1.5, 0.1), "{:?}", info.duration);
    // The voice, not the clip's own sound: its tone starts 1 s in.
    assert!(level(&ffmpeg, &destination, 0.1, 0.8) < -60.0);
    assert!(level(&ffmpeg, &destination, 1.1, 0.3) > -30.0);
    assert!(!recorder.progress.borrow().is_empty());
}

#[test]
fn a_set_picture_covers_the_frame() {
    let picture = ffmpeg()
        .cover_picture(&fixture("still-640x360.png"), (180, 320))
        .unwrap();
    assert_eq!((picture.width, picture.height), (180, 320));
    assert_eq!(picture.rgb.len(), 180 * 320 * 3);
    assert!(
        ffmpeg()
            .cover_picture(&fixture("voice-3s.mp3"), (180, 320))
            .is_err()
    );
}

#[test]
fn a_control_video_whose_voice_will_not_read_says_why() {
    let ffmpeg = ffmpeg();
    let dir = scratch("control-no-voice");
    let output = control_output((320, 180), 25_000, secs(2.0));
    let destination = dir.join("control.mp4");
    let cut = VoiceCut {
        path: dir.join("gone.mp3"),
        from: secs(0.0),
        length: secs(2.0),
    };
    let mut sink = ffmpeg.control_writer(&destination, &output, &cut).unwrap();
    let frame = [0, 0, 0, 255].repeat(320 * 180);
    let failed = (0..50).find_map(|_| sink.write(&frame).err());
    let error = match failed {
        Some(error) => error,
        None => sink.finish().unwrap_err(),
    };
    assert!(
        matches!(&error, MediaError::Failed { log, .. } if log.contains("gone.mp3")),
        "{error:?}"
    );
    assert!(!destination.exists());
}

/// The short of [`short_plan`]: two shots, the second from 1.5 s.
fn two_shots(ffmpeg: &Ffmpeg, dir: &Path) -> PathBuf {
    let short = dir.join("short.mp4");
    ffmpeg
        .render(
            &short_plan(),
            &vertical(VideoEncoder::OpenH264),
            None,
            &short,
            &Recorder::default(),
        )
        .unwrap();
    short
}

#[test]
fn an_analysis_copy_is_small_and_says_where_the_shot_changes() {
    let ffmpeg = ffmpeg();
    let dir = scratch("analysis-copy");
    let short = two_shots(&ffmpeg, &dir);
    let copy = dir.join("copy.mp4");
    let recorder = Recorder::default();

    // The excerpt starts half a second in and runs to the end.
    let changes = ffmpeg
        .analysis_copy(&short, secs(0.5), secs(3.0), &copy, &recorder)
        .unwrap();

    assert_eq!(changes.len(), 1, "{changes:?}");
    assert!(close(changes[0], 1.0, 0.1), "{changes:?}");
    let info = ffmpeg.probe(&copy).unwrap();
    assert!(close(info.duration, 3.0, 0.6), "{:?}", info.duration);
    let video = info.video.unwrap();
    assert_eq!((video.codec.as_str(), video.height), ("h264", 360));
    assert_eq!(video.frame_rate, (2, 1));
    assert_eq!(info.audio.unwrap().channels, 1);
    // Nothing but the two videos is left: no partial file, no notes.
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    assert!(!recorder.progress.borrow().is_empty());
}

#[test]
fn a_video_in_one_shot_has_an_analysis_copy_too() {
    let ffmpeg = ffmpeg();
    let dir = scratch("analysis-one-shot");
    let short = two_shots(&ffmpeg, &dir);
    let copy = dir.join("copy.mp4");

    let changes = ffmpeg
        .analysis_copy(&short, Duration::ZERO, secs(1.0), &copy, &())
        .unwrap();

    assert!(changes.is_empty(), "{changes:?}");
    assert!(ffmpeg.probe(&copy).unwrap().video.is_some());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
}

#[test]
fn an_analysis_copy_does_not_say_where_the_video_was_filmed() {
    let ffmpeg = ffmpeg();
    let dir = scratch("analysis-place");
    let filmed = dir.join("filmed.mp4");
    let made = std::process::Command::new(ffmpeg.ffmpeg_path())
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(fixture("clip-a.mp4"))
        .args(["-c", "copy", "-metadata", "location=+48.8584+002.2945/"])
        .arg(&filmed)
        .status()
        .unwrap();
    assert!(made.success());
    let says = |path: &Path| {
        let bytes = std::fs::read(path).unwrap();
        bytes.windows(4).any(|at| at == b"loci" || at == b"\xa9xyz")
    };
    assert!(says(&filmed), "the phone's video says it");
    let copy = dir.join("copy.mp4");
    ffmpeg
        .analysis_copy(&filmed, Duration::ZERO, secs(1.0), &copy, &())
        .unwrap();
    assert!(!says(&copy));
}

#[test]
fn a_cancelled_analysis_copy_leaves_no_file() {
    let ffmpeg = ffmpeg();
    let dir = scratch("analysis-cancel");
    let recorder = Recorder::default();
    recorder.stop.set(true);
    let error = ffmpeg
        .analysis_copy(
            &fixture("clip-a.mp4"),
            Duration::ZERO,
            secs(2.0),
            &dir.join("copy.mp4"),
            &recorder,
        )
        .unwrap_err();
    assert!(matches!(error, MediaError::Cancelled), "{error}");
    assert!(std::fs::read_dir(&dir).unwrap().next().is_none());
}

#[test]
fn a_file_with_no_picture_has_no_analysis_copy() {
    let ffmpeg = ffmpeg();
    let dir = scratch("analysis-sound");
    let error = ffmpeg
        .analysis_copy(
            &fixture("voice-3s.mp3"),
            Duration::ZERO,
            secs(2.0),
            &dir.join("copy.mp4"),
            &Recorder::default(),
        )
        .unwrap_err();
    assert!(matches!(error, MediaError::Failed { .. }), "{error}");
    assert!(std::fs::read_dir(&dir).unwrap().next().is_none());
}

#[test]
fn measures_the_loudness_of_an_excerpt_only() {
    let ffmpeg = ffmpeg();
    let recorder = Recorder::default();
    let whole = ffmpeg
        .excerpt_loudness(
            &fixture("voice-3s.mp3"),
            Duration::ZERO,
            secs(3.0),
            &recorder,
        )
        .unwrap()
        .unwrap();
    assert!(whole.integrated.is_finite() && whole.integrated < 0.0);
    let measured = ffmpeg
        .measure_loudness(&fixture("voice-3s.mp3"), &recorder)
        .unwrap();
    assert!((whole.integrated - measured.integrated).abs() < 0.5);
    // A picture has no sound to measure.
    assert_eq!(
        ffmpeg
            .excerpt_loudness(
                &fixture("still-640x360.png"),
                Duration::ZERO,
                secs(1.0),
                &recorder
            )
            .unwrap(),
        None
    );
}

/// One clip of `source` for `seconds`, in `finish`, framed as `framing`.
fn finished_plan(source: ClipSource, seconds: f64, framing: Framing, finish: Finish) -> RenderPlan {
    RenderPlan {
        video: vec![VideoClip {
            source,
            start: Duration::ZERO,
            duration: secs(seconds),
            framing,
            transition: None,
            motion: None,
            depth: None,
            slowed: None,
            offset: Duration::ZERO,
            last_frame: None,
            finish,
        }],
        audio: Vec::new(),
        captions: None,
        skipped: Duration::ZERO,
        credits: Vec::new(),
        extras: Default::default(),
    }
}

/// Every frame `plan` previews at `size`, 30 fps.
fn finished_frames(plan: &RenderPlan, size: FrameSize) -> Vec<Vec<u8>> {
    ffmpeg()
        .preview(plan, Duration::ZERO, size, (30, 1))
        .unwrap()
        .map(|frame| frame.bgra)
        .collect()
}

/// What the finishes change on a frame, from its BGRA pixels.
#[derive(Debug, Clone, Copy)]
struct Look {
    /// Mean of each pixel's max minus min channel.
    saturation: f64,
    /// Standard deviation of the luma.
    contrast: f64,
    /// Mean luma of the four corners' tenths over the middle's.
    corners: f64,
}

fn luma(pixel: &[u8]) -> f64 {
    0.114 * f64::from(pixel[0]) + 0.587 * f64::from(pixel[1]) + 0.299 * f64::from(pixel[2])
}

fn look(bgra: &[u8], size: FrameSize) -> Look {
    let (width, height) = (size.width as usize, size.height as usize);
    let pixels: Vec<&[u8]> = bgra.chunks(4).collect();
    let count = pixels.len() as f64;
    let saturation = pixels
        .iter()
        .map(|p| f64::from(*p[..3].iter().max().unwrap() - *p[..3].iter().min().unwrap()))
        .sum::<f64>()
        / count;
    let lumas: Vec<f64> = pixels.iter().map(|p| luma(p)).collect();
    let mean = lumas.iter().sum::<f64>() / count;
    let contrast = (lumas.iter().map(|l| (l - mean).powi(2)).sum::<f64>() / count).sqrt();
    let region = |xs: std::ops::Range<usize>, ys: std::ops::Range<usize>| {
        let mut sum = 0.0;
        let mut n = 0.0;
        for y in ys {
            for x in xs.clone() {
                sum += lumas[y * width + x];
                n += 1.0;
            }
        }
        sum / n
    };
    let (w10, h10) = (width / 10, height / 10);
    // The top corners: the bottom ones are the bars' black.
    let corner = (region(0..w10, 0..h10) + region(width - w10..width, 0..h10)) / 2.0;
    let middle = region(width / 2 - w10..width / 2 + w10, 0..h10);
    Look {
        saturation,
        contrast,
        corners: corner / middle,
    }
}

/// How much bluer the grey shadows of `reference` (darker than a
/// quarter) are in `graded`, and how much redder its grey highlights
/// (brighter than three quarters), than they were.
fn split(reference: &[u8], graded: &[u8]) -> (f64, f64) {
    let blue_over_red = |p: &[u8]| f64::from(p[0]) - f64::from(p[2]);
    let (mut cool, mut shadows, mut warm, mut highlights) = (0.0, 0.0, 0.0, 0.0);
    for (before, after) in reference.chunks(4).zip(graded.chunks(4)) {
        let grey = before[..3].iter().max().unwrap() - before[..3].iter().min().unwrap() < 16;
        let change = blue_over_red(after) - blue_over_red(before);
        match luma(before) {
            l if grey && l < 64.0 => {
                cool += change;
                shadows += 1.0;
            }
            l if grey && l > 192.0 => {
                warm -= change;
                highlights += 1.0;
            }
            _ => {}
        }
    }
    (
        cool / f64::max(shadows, 1.0),
        warm / f64::max(highlights, 1.0),
    )
}

#[test]
fn each_finish_grades_the_test_card_as_it_says_in_both_frame_shapes() {
    let ffmpeg = ffmpeg();
    let dir = scratch("finish-card");
    let card = dir.join("card.png");
    ffmpeg.draw_test_card(&card).unwrap();
    let picture = ffmpeg.probe(&card).unwrap().video.unwrap();
    assert_eq!(
        (picture.width, picture.height),
        bardo_media::ffmpeg::TEST_CARD
    );
    for size in [FrameSize::new(320, 180), FrameSize::new(180, 320)] {
        let frame = |finish: Finish| {
            let plan = finished_plan(
                ClipSource::Still(card.clone()),
                0.1,
                Framing::Crop { x: 0.5, y: 0.5 },
                finish,
            );
            finished_frames(&plan, size).remove(0)
        };
        let none = frame(Finish::None);
        let plain = look(&none, size);
        // A square-pixel picture is conformed as it is.
        let neutral = frame(Finish::Neutral);
        let most = none
            .iter()
            .zip(&neutral)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(most <= 2, "{size:?}: neutral differs by {most}");
        let graded = |finish: Finish| {
            let bgra = frame(finish);
            assert_ne!(bgra, none, "{finish} on {size:?} changes nothing");
            look(&bgra, size)
        };
        let documentary = graded(Finish::Documentary);
        assert!(
            documentary.contrast > plain.contrast,
            "{size:?} documentary {documentary:?} vs {plain:?}"
        );
        let aged = graded(Finish::Aged);
        assert!(
            aged.saturation < plain.saturation * 0.8,
            "{size:?} aged {aged:?} vs {plain:?}"
        );
        assert!(
            aged.corners < plain.corners * 0.97,
            "{size:?} aged vignette {aged:?} vs {plain:?}"
        );
        let cinematic = graded(Finish::Cinematic);
        assert!(
            cinematic.contrast > plain.contrast,
            "{size:?} cinematic {cinematic:?} vs {plain:?}"
        );
        let (cool, warm) = split(&none, &frame(Finish::Cinematic));
        assert!(
            cool > 2.0 && warm > 2.0,
            "{size:?} cinematic split: shadows {cool} cooler, highlights {warm} warmer"
        );
        let vivid = graded(Finish::Vivid);
        assert!(
            vivid.saturation > plain.saturation * 1.15 && vivid.contrast > plain.contrast,
            "{size:?} vivid {vivid:?} vs {plain:?}"
        );
    }
}

/// How combed a frame is: the mean distance of each line from the
/// average of the lines around it, over the luma.
fn combing(bgra: &[u8], size: FrameSize) -> f64 {
    let (width, height) = (size.width as usize, size.height as usize);
    let at = |x: usize, y: usize| luma(&bgra[(y * width + x) * 4..][..4]);
    let mut sum = 0.0;
    for y in 1..height - 1 {
        for x in 0..width {
            sum += (at(x, y) - (at(x, y - 1) + at(x, y + 1)) / 2.0).abs();
        }
    }
    sum / ((height - 2) * width) as f64
}

#[test]
fn the_conform_deinterlaces_interlaced_footage_and_keeps_the_cut_rate() {
    let ffmpeg = ffmpeg();
    let dir = scratch("finish-interlaced");
    // Each frame woven from two fields 1/50 s apart: combed wherever the
    // picture moves. Marked interlaced (top field first), at 25 fps.
    let interlaced = dir.join("interlaced.mpg");
    let made = std::process::Command::new(ffmpeg.ffmpeg_path())
        .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
        .arg("testsrc2=s=320x120:r=50,weave=first_field=top,setparams=field_mode=tff")
        .args([
            "-t",
            "1",
            "-c:v",
            "mpeg2video",
            "-flags",
            "+ildct+ilme",
            "-top",
            "1",
            "-q:v",
            "2",
        ])
        .arg(&interlaced)
        .status()
        .unwrap();
    assert!(made.success());
    let size = FrameSize::new(320, 240);
    let combed = |finish: Finish| {
        let plan = finished_plan(
            ClipSource::Video(interlaced.clone()),
            0.8,
            Framing::Fit,
            finish,
        );
        let frames = finished_frames(&plan, size);
        // 0.8 s of 25 fps footage at the cut's 30 fps: every frame there.
        assert_eq!(frames.len(), 24, "{finish}");
        frames.iter().map(|frame| combing(frame, size)).sum::<f64>() / frames.len() as f64
    };
    let as_it_comes = combed(Finish::None);
    let conformed = combed(Finish::Neutral);
    assert!(
        conformed < as_it_comes * 0.7,
        "combing {conformed} conformed vs {as_it_comes} as it comes"
    );
}

#[test]
fn the_conform_squares_pixels_before_the_framing() {
    let ffmpeg = ffmpeg();
    let dir = scratch("finish-square");
    // 320 × 240 stored, shown 16:9: pixels 4:3 wide.
    let wide = dir.join("anamorphic.mp4");
    let made = std::process::Command::new(ffmpeg.ffmpeg_path())
        .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
        .arg("color=c=0xC0C0C0:s=320x240:r=25,setsar=4/3")
        .args(["-t", "1", "-c:v", "mpeg4", "-q:v", "2"])
        .arg(&wide)
        .status()
        .unwrap();
    assert!(made.success());
    let size = FrameSize::new(320, 180);
    let left_edge = |finish: Finish| {
        let plan = finished_plan(ClipSource::Video(wide.clone()), 0.2, Framing::Fit, finish);
        let frame = finished_frames(&plan, size).remove(0);
        luma(&frame[(90 * 320 + 4) * 4..][..4])
    };
    // As it comes the stored 4:3 shape is fitted, with bars at the sides;
    // conformed, the 16:9 picture it shows fills the frame.
    assert!(left_edge(Finish::None) < 30.0);
    assert!(left_edge(Finish::Neutral) > 150.0);
}

#[test]
fn a_copy_s_frames_and_sound_are_read_through_a_pipe() {
    use bardo_domain::{Crop, FramesRead};
    let ffmpeg = ffmpeg();
    let dir = scratch("analysis-reads");
    let short = two_shots(&ffmpeg, &dir);
    let copy = dir.join("copy.mp4");
    ffmpeg
        .analysis_copy(&short, secs(0.0), secs(3.0), &copy, &Recorder::default())
        .unwrap();

    let read = FramesRead {
        start: secs(0.5),
        end: secs(2.5),
        fps: 1.0,
        width: 96,
        height: 54,
        crop: Some(Crop {
            x: 0,
            y: 0,
            width: 160,
            height: 90,
        }),
    };
    let frames = ffmpeg.read_frames(&copy, &read).unwrap();
    assert_eq!(
        frames.iter().map(|frame| frame.at).collect::<Vec<_>>(),
        [secs(0.5), secs(1.5)]
    );
    for frame in &frames {
        assert_eq!(&frame.jpeg[..2], &[0xFF, 0xD8]);
        assert_eq!(&frame.jpeg[frame.jpeg.len() - 2..], &[0xFF, 0xD9]);
    }

    // A start between the copy's frames, at its full rate: one frame per
    // time asked, none dropped at the start.
    let between = FramesRead {
        start: secs(0.3),
        end: secs(1.3),
        fps: 2.0,
        width: 96,
        height: 54,
        crop: None,
    };
    let frames = ffmpeg.read_frames(&copy, &between).unwrap();
    assert_eq!(frames.len(), between.times().len());
    assert_eq!(frames[0].at, secs(0.3));

    let sound = ffmpeg.read_sound(&copy, secs(1.0), secs(2.0)).unwrap();
    assert_eq!(&sound[..4], b"RIFF");
    let samples = sound.len() - 44;
    // One second of 16 kHz 16-bit mono, give or take a frame of AAC.
    assert!((30_000..=34_000).contains(&samples), "{samples}");
    // Nothing was written next to the copy.
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
}

/// A shot of a clip replaced by another clip (#645): the stretches join in
/// order at one size and frame rate, silent.
#[test]
fn stretches_of_videos_join_into_one_silent_clip() {
    use bardo_media::ffmpeg::VideoPart;
    let ffmpeg = ffmpeg();
    let dir = scratch("join");
    // Two test clips of different sizes and rates.
    let make = |name: &str, size: &str, rate: u32, seconds: u32| {
        let path = dir.join(name);
        let status = std::process::Command::new(ffmpeg.ffmpeg_path())
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
            ])
            .arg(format!(
                "testsrc2=size={size}:rate={rate}:duration={seconds}"
            ))
            .args(["-f", "lavfi", "-i"])
            .arg(format!("sine=duration={seconds}"))
            .args(["-shortest", "-pix_fmt", "yuv420p", "-c:v", "mpeg4"])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        path
    };
    let base = make("base.mp4", "640x360", 24, 6);
    let shot = make("shot.mp4", "648x360", 30, 4);
    let joined = dir.join("joined.mp4");
    let encoder = ffmpeg
        .detect_encoders()
        .for_drawn_clips()
        .expect("an encoder for drawn clips");
    let part = |path: &PathBuf, from: f64, to: f64| VideoPart {
        path: path.clone(),
        from: secs(from),
        to: secs(to),
    };
    ffmpeg
        .join_video(
            &[
                part(&base, 0.0, 2.0),
                part(&shot, 0.0, 3.0),
                part(&base, 5.0, 6.0),
            ],
            (640, 360),
            24,
            encoder,
            &joined,
            &Recorder::default(),
        )
        .unwrap();
    let info = ffmpeg.probe(&joined).unwrap();
    let video = info.video.unwrap();
    assert_eq!((video.width, video.height), (640, 360));
    assert!(info.audio.is_none(), "silent");
    let length = info.duration.as_secs_f64();
    assert!((length - 6.0).abs() < 0.1, "{length}");
    assert!(!dir.join("joined.partial.mp4").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A made talk: 100 seconds in three shots (cut at 30 and 70 s) whose
/// sound starts a second and a half late: a tone with short breaths, and
/// one long pause from 40 to 42 s of the file.
fn made_talk(ffmpeg: &Ffmpeg, dir: &Path) -> PathBuf {
    let talk = dir.join("talk.mp4");
    let shot = |color: &str, length: u32| {
        [
            "-f".to_owned(),
            "lavfi".to_owned(),
            "-i".to_owned(),
            format!("color=c={color}:s=320x180:r=10:d={length}"),
        ]
    };
    let made = std::process::Command::new(ffmpeg.ffmpeg_path())
        .args(["-hide_banner", "-loglevel", "error"])
        .args(shot("red", 30))
        .args(shot("blue", 40))
        .args(shot("green", 30))
        .args(["-itsoffset", "1.5", "-f", "lavfi", "-i"])
        .arg(
            "aevalsrc=0.5*sin(880*PI*t)*gt(mod(t\\,3)\\,0.4)*not(between(t\\,38.5\\,40.5))\
             :s=44100:d=98.5",
        )
        .args(["-filter_complex", "[0:v][1:v][2:v]concat=n=3[v]"])
        .args(["-map", "[v]", "-map", "3:a", "-c:v", "libopenh264"])
        .args(["-c:a", "aac", "-metadata", "title=Private title"])
        .arg(&talk)
        .status()
        .unwrap();
    assert!(made.success());
    talk
}

/// When the sound of a WAV of 16-bit mono at 16 kHz first gets loud.
fn first_loud(wav: &[u8]) -> f64 {
    let at = wav[44..]
        .as_chunks::<2>()
        .0
        .iter()
        .position(|pair| i16::from_le_bytes(*pair).unsigned_abs() > 4000)
        .expect("something is heard");
    at as f64 / 16_000.0
}

#[test]
fn a_long_sound_is_cut_at_its_pauses_and_its_times_map_back() {
    let ffmpeg = ffmpeg();
    let dir = scratch("reading");
    let talk = made_talk(&ffmpeg, &dir);
    // The mark falls in the middle of a word; the pause before it is cut.
    let cut = ffmpeg.pause_before(&talk, secs(55.0), secs(25.0)).unwrap();
    assert!(close(cut, 41.2, 0.35), "{cut:?}");

    // The first part keeps the silence its sound starts with.
    let first = dir.join("first.mp3");
    ffmpeg
        .sound_part(&talk, Duration::ZERO, cut, &first, &())
        .unwrap();
    let info = ffmpeg.probe(&first).unwrap();
    assert!(info.video.is_none());
    assert!(close(info.duration, cut.as_secs_f64(), 0.1), "{info:?}");
    let audio = info.audio.unwrap();
    assert_eq!((audio.channels, audio.sample_rate), (1, 24_000));
    let bytes = std::fs::read(&first).unwrap();
    assert!(bytes.len() < 400_000, "{}", bytes.len());
    assert!(!bytes.windows(7).any(|window| window == b"Private"));
    let heard = first_loud(&ffmpeg.read_sound(&first, Duration::ZERO, cut).unwrap());
    assert!((heard - 1.9).abs() < 0.1, "{heard}");

    // The second starts in the pause: what is heard in it, counted from
    // the cut, is where the file has it.
    let second = dir.join("second.mp3");
    ffmpeg
        .sound_part(&talk, cut, secs(100.0) - cut, &second, &())
        .unwrap();
    let heard = first_loud(
        &ffmpeg
            .read_sound(&second, Duration::ZERO, secs(20.0))
            .unwrap(),
    );
    let there =
        cut.as_secs_f64() + first_loud(&ffmpeg.read_sound(&talk, cut, cut + secs(20.0)).unwrap());
    assert!(
        (cut.as_secs_f64() + heard - there).abs() < 0.1,
        "{heard} {there}"
    );
    assert!((there - 42.0).abs() < 0.5, "{there}");
}

#[test]
fn shots_found_in_stretches_are_those_of_the_whole() {
    let ffmpeg = ffmpeg();
    let dir = scratch("reading-shots");
    let talk = made_talk(&ffmpeg, &dir);
    let notes = dir.join("notes");
    let found = |start: f64, length: f64| -> Vec<Duration> {
        ffmpeg
            .shot_changes(&talk, secs(start), secs(length), &notes, &())
            .unwrap()
    };
    let whole = found(0.0, 100.0);
    assert_eq!(whole.len(), 2, "{whole:?}");
    assert!(close(whole[0], 30.0, 0.1) && close(whole[1], 70.0, 0.1));
    // A change right where a stretch starts belongs to it alone.
    assert!(found(0.0, 30.0).is_empty());
    let after = found(30.0, 40.0);
    assert_eq!(after.len(), 1, "{after:?}");
    assert!(close(after[0], 30.0, 0.1));
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
}
