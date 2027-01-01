//! A highlight's piece (#708) cut from long videos of every kind a user
//! brings, against the source it came from: the picture and the sound of
//! the piece are where the source has them, to a frame. Needs the pinned
//! ffmpeg, as `tests/ffmpeg.rs` does.
//!
//! The samples flash white and beep together at moments nobody would
//! guess (every 7.3 s, 0.4 s long), so where a flash and a beep come out
//! says where they were taken from. The flash is a patch in the middle, too
//! small for the encoders to put a keyframe there.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use bardo_domain::Finish;
use bardo_media::ffmpeg::{
    AudioClip, AudioTrack, ClipSource, CreditPlace, CreditText, EndCard, Extras, Ffmpeg, FrameSize,
    Framing, Mark, MediaError, Output, PieceCut, ProgressBar, ProxySettings, RenderPlan, Tone,
    VideoClip, VideoEncoder,
};

/// A frame of the slowest sample, and what times rounded to the
/// millisecond add.
const FRAME: f64 = 1.0 / 30.0 + 0.002;
const EVERY: f64 = 7.3;
const LASTS: f64 = 0.4;

fn ffmpeg() -> Ffmpeg {
    Ffmpeg::locate().expect("ffmpeg not found: run `cargo xtask fetch-ffmpeg`")
}

fn secs(seconds: f64) -> Duration {
    Duration::from_secs_f64(seconds)
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bardo-piece-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A minute and a half that flashes and beeps, encoded with `picture`'s
/// options after `filters`, its sound starting at `heard_from`.
fn sample(
    ffmpeg: &Ffmpeg,
    path: &Path,
    filters: &str,
    picture: &[&str],
    heard_from: f64,
    extra: &[&str],
) {
    let on = format!("lt(mod(t,{EVERY}),{LASTS})");
    let output = Command::new(ffmpeg.ffmpeg_path())
        .args(["-v", "error", "-y", "-nostdin", "-f", "lavfi", "-i"])
        .arg(format!(
            "color=c=0x202020:s=320x192:r=30:d=90,\
             drawbox=x=iw/2-40:y=ih/2-40:w=80:h=80:color=white:t=fill:enable='{on}'{filters}"
        ))
        // ffmpeg counts an input from its first moment: put back where it is.
        .args(["-itsoffset", &heard_from.to_string(), "-f", "lavfi", "-i"])
        .arg(format!(
            "aevalsrc='if({on},0.5*sin(2*PI*880*t),0)':s=48000:d=90,atrim=start={heard_from}"
        ))
        .args(["-map", "0:v", "-map", "1:a", "-fps_mode", "vfr"])
        .args(picture)
        .args(extra)
        .arg(path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The plan that plays `length` of the piece from `from`, in its own time,
/// picture and sound alike.
fn plan(picture: &Path, sound: &Path, from: Duration, length: f64) -> RenderPlan {
    RenderPlan {
        video: vec![VideoClip {
            source: ClipSource::Piece(picture.to_owned()),
            start: from,
            duration: secs(length),
            framing: Framing::Fit,
            transition: None,
            motion: None,
            depth: None,
            slowed: None,
            offset: Duration::ZERO,
            last_frame: None,
            finish: Finish::None,
        }],
        audio: vec![AudioTrack {
            clips: vec![AudioClip {
                source: sound.to_owned(),
                start: from,
                duration: secs(length),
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

/// When the picture of `plan` turns white, and when its sound starts, each
/// time.
fn seen_and_heard(ffmpeg: &Ffmpeg, plan: &RenderPlan) -> (Vec<f64>, Vec<f64>) {
    let rises = |levels: Vec<(f64, bool)>| {
        let mut before = true;
        let mut rises = Vec::new();
        for (at, on) in levels {
            if on && !before {
                rises.push(at);
            }
            before = on;
        }
        rises
    };
    let size = FrameSize::new(64, 36);
    let frames = ffmpeg
        .preview(plan, Duration::ZERO, size, (30, 1))
        .unwrap()
        .enumerate()
        .map(|(index, frame)| {
            let bgra = frame.bgra;
            // The middle, inside whatever bars there are.
            let middle = (size.width * (size.height / 2) + size.width / 2) as usize * 4;
            (index as f64 / 30.0, bgra[middle] > 128)
        })
        .collect();
    let sound = ffmpeg.preview_audio(plan, Duration::ZERO).unwrap();
    let mut samples = Vec::new();
    while let Some(chunk) = sound.next_chunk() {
        samples.extend(chunk);
    }
    // 5 ms at a time, stereo at 48 kHz.
    let levels = samples
        .chunks(480)
        .enumerate()
        .map(|(index, chunk)| {
            (
                index as f64 * 0.005,
                chunk.iter().any(|sample| sample.abs() > 0.1),
            )
        })
        .collect();
    (rises(frames), rises(levels))
}

/// The flashes of a sample between two moments, the first whole one on.
fn flashes(from: f64, to: f64) -> Vec<f64> {
    (0..)
        .map(|n| f64::from(n) * EVERY)
        .skip_while(|at| *at < from + 0.1)
        .take_while(|at| *at < to - 0.1)
        .collect()
}

struct Cut {
    piece: PieceCut,
    picture: PathBuf,
    sound: PathBuf,
}

fn cut(ffmpeg: &Ffmpeg, dir: &Path, source: &Path, from: f64, length: f64) -> Cut {
    let picture = dir.join("piece.mp4");
    let sound = dir.join("piece.flac");
    let piece = ffmpeg
        .cut_piece(
            source,
            (secs(from), secs(length)),
            VideoEncoder::OpenH264,
            &picture,
            &sound,
            &(),
        )
        .unwrap();
    let heard = ffmpeg.probe(&sound).unwrap();
    assert!(heard.video.is_none());
    assert!(
        (heard.duration.as_secs_f64() - piece.length.as_secs_f64()).abs() < 0.001,
        "{heard:?} {piece:?}"
    );
    assert!(ffmpeg.probe(&picture).unwrap().audio.is_none());
    // What was made on the way is gone.
    let left = std::fs::read_dir(dir).unwrap().count();
    assert_eq!(left, 3, "the source and the two files of the piece");
    Cut {
        piece,
        picture,
        sound,
    }
}

/// Plays what the source has between `from` and `to`, taken from the
/// piece, and checks every flash and every beep against the source's.
fn lines_up(ffmpeg: &Ffmpeg, cut: &Cut, from: f64, to: f64, heard_from: f64) {
    let start = secs(from) - cut.piece.start;
    let check = |picture: &Path| {
        let (seen, heard) = seen_and_heard(ffmpeg, &plan(picture, &cut.sound, start, to - from));
        let shown = flashes(from, to);
        assert_eq!(seen.len(), shown.len(), "{seen:?} {shown:?}");
        for (seen, at) in seen.iter().zip(&shown) {
            assert!((from + seen - at).abs() <= FRAME, "{seen} of {at}");
        }
        let sounded: Vec<f64> = shown.into_iter().filter(|at| *at >= heard_from).collect();
        assert_eq!(heard.len(), sounded.len(), "{heard:?} {sounded:?}");
        for (heard, at) in heard.iter().zip(&sounded) {
            assert!((from + heard - at).abs() <= FRAME, "{heard} of {at}");
        }
    };
    check(&cut.picture);
    // The preview's smaller copy keeps the same time.
    let proxy = cut.picture.with_file_name("proxy.mkv");
    ffmpeg
        .build_proxy(&cut.picture, &proxy, ProxySettings::DEFAULT, &())
        .unwrap();
    check(&proxy);
}

const H264: [&str; 4] = ["-c:v", "libopenh264", "-b:v", "500k"];

#[test]
fn a_piece_of_h264_starts_at_the_late_keyframe_before_it() {
    let ffmpeg = ffmpeg();
    let dir = scratch("h264");
    let source = dir.join("talk.mp4");
    // A keyframe every 20 s.
    sample(
        &ffmpeg,
        &source,
        "",
        &H264,
        0.0,
        &["-g", "600", "-c:a", "aac"],
    );
    let cut = cut(&ffmpeg, &dir, &source, 33.3, 40.0);
    assert!(cut.piece.copied);
    assert_eq!(cut.piece.start, secs(20.0));
    assert!(cut.piece.length >= secs(53.2), "{:?}", cut.piece);
    lines_up(&ffmpeg, &cut, 38.123, 71.0, 0.0);
    // The seconds before what was asked are there too.
    lines_up(&ffmpeg, &cut, 20.0, 31.0, 0.0);
}

#[test]
fn a_piece_of_hevc_with_reordered_pictures_lines_up() {
    let ffmpeg = ffmpeg();
    let dir = scratch("hevc");
    let source = dir.join("talk.mp4");
    let options = [
        "-c:v",
        "libkvazaar",
        "-kvazaar-params",
        "preset=ultrafast,period=256,gop=8",
    ];
    sample(&ffmpeg, &source, "", &options, 0.0, &["-c:a", "aac"]);
    let cut = cut(&ffmpeg, &dir, &source, 33.3, 40.0);
    assert!(cut.piece.copied);
    lines_up(&ffmpeg, &cut, 38.123, 71.0, 0.0);
}

#[test]
fn a_piece_of_vp9_lines_up() {
    let ffmpeg = ffmpeg();
    let dir = scratch("vp9");
    let source = dir.join("talk.webm");
    let options = [
        "-c:v",
        "libvpx-vp9",
        "-deadline",
        "realtime",
        "-cpu-used",
        "8",
        "-b:v",
        "500k",
        "-g",
        "300",
    ];
    sample(&ffmpeg, &source, "", &options, 0.0, &["-c:a", "libopus"]);
    let cut = cut(&ffmpeg, &dir, &source, 33.3, 40.0);
    assert!(cut.piece.copied);
    lines_up(&ffmpeg, &cut, 38.123, 71.0, 0.0);
}

#[test]
fn a_variable_frame_rate_keeps_its_times() {
    let ffmpeg = ffmpeg();
    for (name, extra) in [
        ("vfr.mkv", &["-g", "90", "-c:a", "aac"][..]),
        ("vfr.mp4", &["-g", "90", "-c:a", "aac"][..]),
    ] {
        let dir = scratch(name);
        let source = dir.join(name);
        // Two pictures of three for a while, then one of twelve, then all;
        // those of a change are always there.
        let uneven = format!(
            ",select='lt(mod(t+0.02,{EVERY}),0.05)+if(lt(mod(t,9),3),mod(n,3),\
             if(lt(mod(t,9),6),not(mod(n,12)),1))'"
        );
        sample(&ffmpeg, &source, &uneven, &H264, 0.0, extra);
        let cut = cut(&ffmpeg, &dir, &source, 33.3, 40.0);
        assert!(cut.piece.copied);
        lines_up(&ffmpeg, &cut, 38.123, 71.0, 0.0);
    }
}

#[test]
fn a_sound_that_starts_late_is_silent_until_then() {
    let ffmpeg = ffmpeg();
    let dir = scratch("late");
    let source = dir.join("talk.mp4");
    sample(
        &ffmpeg,
        &source,
        "",
        &H264,
        11.9,
        &["-g", "150", "-c:a", "aac"],
    );
    let cut = cut(&ffmpeg, &dir, &source, 0.0, 40.0);
    assert_eq!(cut.piece.start, Duration::ZERO);
    lines_up(&ffmpeg, &cut, 1.0, 38.0, 11.9);
}

#[test]
fn a_file_whose_clock_starts_late_is_counted_from_its_start() {
    let ffmpeg = ffmpeg();
    let dir = scratch("ts");
    let source = dir.join("talk.ts");
    sample(
        &ffmpeg,
        &source,
        "",
        &H264,
        0.0,
        &["-g", "150", "-c:a", "aac", "-output_ts_offset", "1234.5"],
    );
    let cut = cut(&ffmpeg, &dir, &source, 33.3, 40.0);
    lines_up(&ffmpeg, &cut, 38.123, 71.0, 0.0);
}

#[test]
fn a_format_a_piece_cannot_hold_is_encoded_once_from_where_it_was_asked() {
    let ffmpeg = ffmpeg();
    let dir = scratch("mpeg2");
    let source = dir.join("talk.mkv");
    let options = ["-c:v", "mpeg2video", "-q:v", "4", "-bf", "2"];
    sample(&ffmpeg, &source, "", &options, 0.0, &["-c:a", "aac"]);
    let cut = cut(&ffmpeg, &dir, &source, 33.3, 40.0);
    assert!(!cut.piece.copied);
    assert_eq!(cut.piece.start, secs(33.3));
    assert!((cut.piece.length.as_secs_f64() - 40.0).abs() < 0.05);
    let info = ffmpeg.probe(&cut.picture).unwrap().video.unwrap();
    assert_eq!(
        (info.codec.as_str(), info.width, info.height),
        ("h264", 320, 192)
    );
    lines_up(&ffmpeg, &cut, 38.123, 71.0, 0.0);
}

#[test]
fn a_keyframe_too_far_back_is_not_worth_copying_from() {
    let ffmpeg = ffmpeg();
    let dir = scratch("far");
    let source = dir.join("talk.mp4");
    sample(
        &ffmpeg,
        &source,
        "",
        &H264,
        0.0,
        &["-g", "9000", "-c:a", "aac"],
    );
    let cut = cut(&ffmpeg, &dir, &source, 65.0, 20.0);
    assert!(!cut.piece.copied);
    assert_eq!(cut.piece.start, secs(65.0));
    lines_up(&ffmpeg, &cut, 65.0, 84.0, 0.0);
}

#[test]
fn a_video_with_no_sound_has_a_silent_voice() {
    let ffmpeg = ffmpeg();
    let dir = scratch("silent");
    let source = dir.join("talk.mp4");
    sample(&ffmpeg, &source, "", &H264, 0.0, &["-g", "150", "-an"]);
    let cut = cut(&ffmpeg, &dir, &source, 33.3, 20.0);
    let (seen, heard) = seen_and_heard(
        &ffmpeg,
        &plan(&cut.picture, &cut.sound, Duration::ZERO, 15.0),
    );
    assert!(!seen.is_empty());
    assert!(heard.is_empty());
}

#[test]
fn a_cut_that_is_stopped_or_fails_leaves_nothing() {
    struct Stop;
    impl bardo_media::ffmpeg::Monitor for Stop {
        fn should_stop(&self) -> bool {
            true
        }
    }
    let ffmpeg = ffmpeg();
    let dir = scratch("stopped");
    let source = dir.join("talk.mp4");
    sample(&ffmpeg, &source, "", &H264, 0.0, &["-c:a", "aac"]);
    let picture = dir.join("piece.mp4");
    let sound = dir.join("piece.flac");
    let stretch = (secs(10.0), secs(30.0));
    let encoder = VideoEncoder::OpenH264;
    assert!(
        ffmpeg
            .cut_piece(&source, stretch, encoder, &picture, &sound, &Stop)
            .is_err()
    );
    // A folder where the sound goes: the picture is not left alone.
    std::fs::create_dir(&sound).unwrap();
    std::fs::write(sound.join("kept"), b"").unwrap();
    assert!(
        ffmpeg
            .cut_piece(&source, stretch, encoder, &picture, &sound, &())
            .is_err()
    );
    std::fs::remove_dir_all(&sound).unwrap();
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
}

#[test]
fn two_stretches_that_meet_mid_beep_line_up_and_make_no_click() {
    let ffmpeg = ffmpeg();
    let dir = scratch("meet");
    let source = dir.join("talk.mp4");
    sample(
        &ffmpeg,
        &source,
        "",
        &H264,
        0.0,
        &["-g", "150", "-c:a", "aac"],
    );
    let cut = cut(&ffmpeg, &dir, &source, 5.0, 60.0);
    // Up to a tenth of a second into the third beep, and on from the
    // silence a second before the sixth: whole frames of the piece.
    let first = (secs(10.0), 12.0 - 0.3);
    let second = (secs(35.5) - cut.piece.start, 5.0);
    let half = 0.005;
    let mut plan = plan(&cut.picture, &cut.sound, first.0, first.1);
    let after = self::plan(&cut.picture, &cut.sound, second.0, second.1);
    plan.video.extend(after.video);
    let clips = &mut plan.audio[0].clips;
    let met = secs(first.1);
    clips[0].duration += secs(half);
    clips[0].fade_out = secs(2.0 * half);
    clips.extend(after.audio.into_iter().flat_map(|track| track.clips));
    clips[1].at = met - secs(half);
    clips[1].start -= secs(half);
    clips[1].duration += secs(half);
    clips[1].fade_in = secs(2.0 * half);

    let (seen, heard) = seen_and_heard(&ffmpeg, &plan);
    let from = cut.piece.start.as_secs_f64() + first.0.as_secs_f64();
    let expected: Vec<f64> = flashes(from, from + first.1 + 0.2)
        .into_iter()
        .map(|at| at - from)
        .chain(
            flashes(35.5, 40.5)
                .into_iter()
                .map(|at| at - 35.5 + first.1),
        )
        .collect();
    assert_eq!((seen.len(), heard.len()), (expected.len(), expected.len()));
    for ((seen, heard), at) in seen.iter().zip(&heard).zip(&expected) {
        assert!((seen - at).abs() <= FRAME, "{seen} of {at}");
        assert!((heard - at).abs() <= FRAME, "{heard} of {at}");
    }
    // The steepest step of the beep itself, and a little for the codec: a
    // voice cut off in the middle of it steps up to its whole height.
    let steepest = 0.5 * std::f32::consts::TAU * 880.0 / 48_000.0 * 1.2;
    let step = |plan: &RenderPlan| {
        let sound = ffmpeg.preview_audio(plan, Duration::ZERO).unwrap();
        let mut samples = Vec::new();
        while let Some(chunk) = sound.next_chunk() {
            samples.extend(chunk);
        }
        samples
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| pair[0])
            .collect::<Vec<f32>>()
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).abs())
            .fold(0.0, f32::max)
    };
    assert!(step(&plan) <= steepest, "{} > {steepest}", step(&plan));
}

/// Cuts `length` from `from` of `source` and checks all of it, first
/// second and last.
fn whole(ffmpeg: &Ffmpeg, dir: &Path, source: &Path, from: f64, length: f64) -> Cut {
    let cut = cut(ffmpeg, dir, source, from, length);
    let end = cut.piece.start.as_secs_f64() + cut.piece.length.as_secs_f64();
    assert!(end + 0.3 >= from + length, "{:?}", cut.piece);
    lines_up(ffmpeg, &cut, from, from + length, 0.0);
    std::fs::remove_file(&cut.picture).unwrap();
    std::fs::remove_file(&cut.sound).unwrap();
    std::fs::remove_file(cut.picture.with_file_name("proxy.mkv")).unwrap();
    cut
}

#[test]
fn a_file_entered_after_the_moment_asked_is_entered_earlier() {
    let ffmpeg = ffmpeg();
    let dir = scratch("entered");
    let source = dir.join("talk.ts");
    let options = ["-g", "750", "-c:a", "aac"];
    sample(&ffmpeg, &source, "", &H264, 0.0, &options);
    // A flash at 43.8 s, long before the next keyframe at 50 s.
    for (from, length) in [(43.0, 20.0), (28.0, 60.0)] {
        assert!(whole(&ffmpeg, &dir, &source, from, length).piece.copied);
    }
    std::fs::remove_file(&source).unwrap();
    let source = dir.join("talk.mpg");
    // With pictures out of order, packets there may have no time.
    for reordered in ["0", "2"] {
        let options = [
            "-c:v",
            "mpeg2video",
            "-q:v",
            "4",
            "-g",
            "300",
            "-bf",
            reordered,
        ];
        sample(&ffmpeg, &source, "", &options, 0.0, &["-c:a", "mp2"]);
        let cut = whole(&ffmpeg, &dir, &source, 43.0, 20.0);
        assert!(!cut.piece.copied);
        assert_eq!(cut.piece.start, secs(43.0));
    }
}

#[test]
fn a_picture_that_ends_before_the_sound_is_held_to_the_end() {
    let ffmpeg = ffmpeg();
    let dir = scratch("held");
    let made = dir.join("whole.mp4");
    sample(
        &ffmpeg,
        &made,
        "",
        &H264,
        0.0,
        &["-g", "150", "-c:a", "aac"],
    );
    let source = dir.join("talk.mkv");
    let output = Command::new(ffmpeg.ffmpeg_path())
        .args(["-v", "error", "-y", "-nostdin", "-t", "50", "-i"])
        .arg(&made)
        .arg("-i")
        .arg(&made)
        .args(["-map", "0:v", "-map", "1:a", "-c", "copy"])
        .arg(&source)
        .output()
        .unwrap();
    assert!(output.status.success());
    std::fs::remove_file(&made).unwrap();
    // Half with a picture, none with one, and past the end of everything.
    for (from, length, comes_to) in [(33.3, 40.0, 40.0), (60.0, 20.0, 20.0), (70.0, 40.0, 20.0)] {
        let cut = cut(&ffmpeg, &dir, &source, from, length);
        assert_eq!(cut.piece.start, secs(from));
        let came = cut.piece.length.as_secs_f64();
        assert!((came - comes_to).abs() < 0.1, "{came} of {comes_to}");
        let (seen, heard) = seen_and_heard(
            &ffmpeg,
            &plan(&cut.picture, &cut.sound, Duration::ZERO, came),
        );
        assert_eq!(seen.len(), flashes(from, from.max(50.0)).len());
        assert_eq!(heard.len(), flashes(from, from + came).len());
        std::fs::remove_file(&cut.picture).unwrap();
        std::fs::remove_file(&cut.sound).unwrap();
    }
}

#[test]
fn a_file_cut_off_on_its_way_gives_only_what_it_holds() {
    let ffmpeg = ffmpeg();
    let dir = scratch("cut-off");
    let source = dir.join("talk.mkv");
    sample(
        &ffmpeg,
        &source,
        "",
        &H264,
        0.0,
        &["-g", "150", "-c:a", "aac"],
    );
    let whole = std::fs::read(&source).unwrap();
    std::fs::write(&source, &whole[..whole.len() * 55 / 100]).unwrap();
    // It still says it is as long as it was.
    let says = ffmpeg.probe(&source).unwrap().duration.as_secs_f64();
    assert!(says > 80.0, "{says}");

    let cut = cut(&ffmpeg, &dir, &source, 30.0, 50.0);
    let end = (cut.piece.start + cut.piece.length).as_secs_f64();
    assert!(end > 40.0 && end < 60.0, "{end}");
    // Past what it holds there is nothing to cut.
    let (picture, sound) = (dir.join("none.mp4"), dir.join("none.flac"));
    let cut = ffmpeg.cut_piece(
        &source,
        (secs(70.0), secs(10.0)),
        VideoEncoder::OpenH264,
        &picture,
        &sound,
        &(),
    );
    assert!(matches!(cut, Err(MediaError::PastEnd)) && !picture.exists() && !sound.exists());
}

#[test]
fn a_vertical_render_of_a_piece_keeps_its_sound_and_names_its_source() {
    let ffmpeg = ffmpeg();
    let dir = scratch("render");
    let source = dir.join("talk.mp4");
    sample(&ffmpeg, &source, "", &H264, 0.0, &["-c:a", "aac"]);
    let cut = cut(&ffmpeg, &dir, &source, 34.0, 12.0);
    // The flash and the beep of 36.5 s fall 1.5 s in.
    let start = secs(35.0) - cut.piece.start;
    let mut made = plan(&cut.picture, &cut.sound, start, 4.0);
    made.credits = vec![CreditText {
        lines: vec!["Video: @the_talk".into()],
        at: Duration::ZERO,
        duration: secs(1.0),
        place: CreditPlace::Source,
    }];
    let output = Output {
        size: FrameSize::new(360, 640),
        fps: (30, 1),
        encoder: VideoEncoder::OpenH264,
        video_bitrate: 2_000_000,
        audio_bitrate: 128_000,
    };
    let rendered = dir.join("rendered.mp4");
    ffmpeg.render(&made, &output, None, &rendered, &()).unwrap();

    // Where bright rows are, as shares of the height.
    let rows = |at: f64| -> Vec<f64> {
        let frame = ffmpeg.frame_at(&rendered, secs(at), output.size).unwrap();
        frame
            .bgra
            .chunks(output.size.width as usize * 4)
            .enumerate()
            .filter(|(_, row)| row.chunks(4).any(|pixel| pixel[0] > 160))
            .map(|(row, _)| row as f64 / f64::from(output.size.height))
            .collect()
    };
    let named = rows(0.5);
    assert!(!named.is_empty(), "the source is named");
    assert!(
        named.iter().all(|row| (0.09..0.2).contains(row)),
        "{named:?}"
    );
    assert!(rows(1.2).is_empty(), "and only while it is asked to be");

    let (seen, heard) = seen_and_heard(&ffmpeg, &plan(&rendered, &rendered, Duration::ZERO, 4.0));
    let [seen] = seen[..] else {
        panic!("one flash: {seen:?}")
    };
    let [heard] = heard[..] else {
        panic!("one beep: {heard:?}")
    };
    assert!((seen - 1.5).abs() <= FRAME, "{seen}");
    // The encoder's own padding may add a few milliseconds.
    assert!((heard - 1.5).abs() <= FRAME + 0.03, "{heard}");
}

/// A cut with its pauses taken out (#713) is many clips of one piece, one
/// after the other, read as one.
#[test]
fn a_cut_of_many_close_clips_lines_up() {
    let ffmpeg = ffmpeg();
    let dir = scratch("many");
    let source = dir.join("talk.mp4");
    sample(
        &ffmpeg,
        &source,
        "",
        &H264,
        0.0,
        &["-g", "150", "-c:a", "aac"],
    );
    let cut = cut(&ffmpeg, &dir, &source, 5.0, 60.0);
    let begin = cut.piece.start.as_secs_f64();
    let mut whole = plan(&cut.picture, &cut.sound, Duration::ZERO, 1.0);
    whole.video.clear();
    whole.audio[0].clips.clear();
    let (mut at, mut from) = (0.0, 1.0);
    let mut expected = Vec::new();
    for index in 0..24 {
        // From 1 s to 2.5 s, half a second to the next.
        let length = 1.0 + f64::from(index % 4) * 0.5;
        let clip = plan(&cut.picture, &cut.sound, secs(from), length);
        whole.video.extend(clip.video);
        whole.audio[0].clips.push(AudioClip {
            at: secs(at),
            ..clip.audio[0].clips[0].clone()
        });
        expected.extend(
            (0..)
                .map(|n| f64::from(n) * EVERY - begin - from)
                .skip_while(|flash| *flash < 0.05)
                .take_while(|flash| *flash < length - 0.05)
                .map(|flash| at + flash),
        );
        at += length;
        from += length + 0.5;
    }
    assert!(expected.len() >= 4, "{expected:?}");
    let (seen, heard) = seen_and_heard(&ffmpeg, &whole);
    // A clip that starts on a flash turns white where it starts.
    for at in &expected {
        assert!(
            seen.iter().any(|seen| (seen - at).abs() <= FRAME),
            "{seen:?} {at}"
        );
        assert!(
            heard.iter().any(|heard| (heard - at).abs() <= FRAME),
            "{heard:?} {at}"
        );
    }
    let frames = ffmpeg
        .preview(&whole, Duration::ZERO, FrameSize::new(64, 36), (30, 1))
        .unwrap()
        .count();
    assert_eq!(frames, (at * 30.0).round() as usize);
}

#[test]
fn a_render_carries_its_mark_its_bar_its_card_and_its_tones() {
    let ffmpeg = ffmpeg();
    let dir = scratch("extras");
    let source = dir.join("talk.mp4");
    sample(&ffmpeg, &source, "", &H264, 0.0, &["-c:a", "aac"]);
    let cut = cut(&ffmpeg, &dir, &source, 34.0, 12.0);
    let mark = dir.join("a mark, 100%.png");
    let made = Command::new(ffmpeg.ffmpeg_path())
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=200x100",
        ])
        .args(["-frames:v", "1"])
        .arg(&mark)
        .status()
        .unwrap();
    assert!(made.success());
    // Nothing flashes or beeps from 37 s on.
    let start = secs(37.2) - cut.piece.start;
    let mut plan = plan(&cut.picture, &cut.sound, start, 4.0);
    let black = VideoClip {
        source: ClipSource::Black,
        start: Duration::ZERO,
        duration: secs(2.0),
        ..plan.video[0].clone()
    };
    plan.video.push(black);
    plan.extras = Extras {
        mark: Some(Mark {
            source: mark,
            until: secs(4.0),
        }),
        bar: Some(ProgressBar {
            colour: 0x00FF00,
            until: secs(4.0),
            elapsed: Duration::ZERO,
        }),
        end_card: Some(EndCard {
            at: secs(4.0),
            duration: secs(2.0),
            name: "Deep Sea".into(),
            lines: vec!["Full video".into()],
            ground: 0x0E1424,
            ink: 0xFFFFFF,
        }),
        tones: vec![Tone {
            at: secs(1.0),
            duration: secs(0.5),
            gain_db: 0.0,
        }],
    };
    let output = Output {
        size: FrameSize::new(720, 1280),
        fps: (30, 1),
        encoder: VideoEncoder::OpenH264,
        video_bitrate: 4_000_000,
        audio_bitrate: 128_000,
    };
    let rendered = dir.join("rendered.mp4");
    ffmpeg.render(&plan, &output, None, &rendered, &()).unwrap();
    // Red, green and blue at a place of the frame, as shares of it.
    let pixel = |at: f64, x: f64, y: f64| -> [u8; 3] {
        let frame = ffmpeg.frame_at(&rendered, secs(at), output.size).unwrap();
        let column = (x * f64::from(output.size.width)) as usize;
        let row = (y * f64::from(output.size.height)) as usize;
        let from = (row * output.size.width as usize + column) * 4;
        [frame.bgra[from + 2], frame.bgra[from + 1], frame.bgra[from]]
    };
    let near = |[r, g, b]: [u8; 3], asked: u32| {
        [(r, asked >> 16), (g, asked >> 8), (b, asked)]
            .iter()
            .all(|(level, asked)| level.abs_diff((asked & 0xFF) as u8) <= 8)
    };
    let is = |[r, g, b]: [u8; 3], red: bool, green: bool, blue: bool| {
        [(r, red), (g, green), (b, blue)]
            .iter()
            .all(|(level, on)| (*level > 120) == *on)
    };
    let corner = (0.9, 0.16);
    assert!(is(pixel(2.0, corner.0, corner.1), true, false, false));
    // Halfway through, the bar reaches halfway.
    assert!(is(pixel(2.0, 0.4, 0.998), false, true, false));
    assert!(!is(pixel(2.0, 0.6, 0.998), false, true, false));
    // The card is alone on its ground.
    for (x, y) in [corner, (0.4, 0.998), (0.02, 0.5)] {
        let ground = pixel(5.0, x, y);
        // The piece's file does not say its range: the card keeps its own.
        assert!(near(ground, 0x0E1424), "{x} {y} {ground:?}");
    }
    let sound = ffmpeg.preview_audio(&plan, Duration::ZERO).unwrap();
    let mut samples = Vec::new();
    while let Some(chunk) = sound.next_chunk() {
        samples.extend(chunk);
    }
    let loud = |from: f64, to: f64| {
        samples[(from * 96_000.0) as usize..(to * 96_000.0) as usize]
            .iter()
            .fold(0.0_f32, |most, sample| most.max(sample.abs()))
    };
    let heard = [loud(0.1, 0.9), loud(1.1, 1.4), loud(1.6, 5.9)];
    assert!(
        heard[0] < 0.01 && heard[1] > 0.05 && heard[2] < 0.01,
        "{heard:?}"
    );
}

/// Where each beep of `samples` starts, one channel at 48 kHz.
fn beeps(samples: &[i16]) -> Vec<f64> {
    let mut starts = Vec::new();
    let mut quiet = usize::MAX;
    for (index, sample) in samples.iter().enumerate() {
        if sample.abs() > 3_000 {
            if quiet > 4_800 {
                starts.push(index as f64 / 48_000.0);
            }
            quiet = 0;
        } else {
            quiet = quiet.saturating_add(1);
        }
    }
    starts
}

#[test]
fn another_voice_laid_over_a_pieces_keeps_every_word_in_its_place() {
    use bardo_media::voice::{delay, part, sample_at};

    let ffmpeg = ffmpeg();
    let dir = scratch("voice");
    let (source, sent, answer, first, second) = (
        dir.join("source.flac"),
        dir.join("sent.wav"),
        dir.join("answer.mp3"),
        dir.join("piece-1.flac"),
        dir.join("piece-1-voice-2.flac"),
    );
    // A quarter of a second of sound every second, in two channels.
    let made = Command::new(ffmpeg.ffmpeg_path())
        .args(["-v", "error", "-y", "-nostdin", "-f", "lavfi", "-i"])
        .arg("aevalsrc='if(lt(mod(t+0.6,1),0.25),0.4*sin(2*PI*330*t),0)':s=44100:d=12")
        .args(["-ac", "2"])
        .arg(&source)
        .output()
        .unwrap();
    assert!(made.status.success());
    let sound = ffmpeg.read_voice(&source).unwrap();
    assert_eq!((sound.channels, sound.len()), (2, 12 * 48_000));
    ffmpeg.write_voice(&sound, &first).unwrap();
    assert_eq!(ffmpeg.read_voice(&first).unwrap(), sound, "nothing is lost");

    // Two stretches go to a provider, which answers in another voice.
    let stretches = [secs(1.0)..secs(4.5), secs(7.0)..secs(9.5)];
    let gap = secs(0.3);
    let asked = part(
        &stretches.clone().map(|range| sound.mono(&range)),
        gap,
        Duration::ZERO,
    );
    std::fs::write(&sent, asked.wav()).unwrap();
    let voiced = Command::new(ffmpeg.ffmpeg_path())
        .args(["-v", "error", "-y", "-nostdin", "-i"])
        .arg(&sent)
        .args(["-af", "aeval=0.6*val(0)*sin(2*PI*150*t)"])
        // No header that says how much of its start is the encoder's own.
        .args(["-ar", "44100", "-b:a", "128k", "-write_xing", "0"])
        .arg(&answer)
        .output()
        .unwrap();
    assert!(
        voiced.status.success(),
        "{}",
        String::from_utf8_lossy(&voiced.stderr)
    );
    let answered = ffmpeg.read_voice(&answer).unwrap();
    assert_eq!(answered.channels, 1);
    let late = delay(&asked.samples, &answered.samples);
    let mut voice = sound.clone();
    let mut at = Duration::ZERO;
    for range in &stretches {
        voice.lay(range, &answered.samples, sample_at(at) + late, true);
        at += range.end - range.start + gap;
    }
    ffmpeg.write_voice(&voice, &second).unwrap();
    let kept = ffmpeg.read_voice(&second).unwrap();
    assert_eq!(kept.len(), sound.len(), "as long as it was");
    let whole = secs(0.0)..secs(12.0);
    let (was, is) = (beeps(&sound.mono(&whole)), beeps(&kept.mono(&whole)));
    assert_eq!(was.len(), is.len());
    for (was, is) in was.iter().zip(&is) {
        assert!((was - is).abs() < 0.012, "a word at {was} is said at {is}");
    }
    // What was not sent is as it was, to the sample.
    for (from, to) in [(0.0, 1.0), (4.5, 7.0), (9.5, 12.0)] {
        let place = |at: f64| (at * 48_000.0) as usize * 2;
        assert_eq!(
            kept.samples[place(from)..place(to)],
            sound.samples[place(from)..place(to)]
        );
    }
    assert_ne!(kept.samples, sound.samples);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A picture held before the piece (#715) is one frame of it for as long as
/// the narrator speaks, sharp or blurred, with the piece's sound silent
/// under it; the piece then starts where it should.
#[test]
fn a_held_frame_stands_still_and_silent_before_the_piece() {
    let ffmpeg = ffmpeg();
    let dir = scratch("held-frame");
    let path = dir.join("held.mp4");
    let picture = ["-c:v", "libopenh264", "-b:v", "1M", "-g", "250"];
    sample(&ffmpeg, &path, "", &picture, 0.0, &["-c:a", "aac"]);
    // A piece's sound is a FLAC.
    let sound = dir.join("held.flac");
    let made = Command::new(ffmpeg.ffmpeg_path())
        .args(["-v", "error", "-y", "-nostdin", "-i"])
        .arg(&path)
        .arg(&sound)
        .status();
    assert!(made.unwrap().success());
    let edge = |blurred| {
        // The frame held is in the middle of the flash at 7.3 s.
        let mut held = plan(&path, &sound, secs(10.0), 6.0);
        held.audio[0].clips[0].at = secs(2.0);
        let piece = held.video[0].clone();
        held.video.insert(
            0,
            VideoClip {
                source: ClipSource::Held {
                    path: path.clone(),
                    blurred,
                },
                start: secs(7.5),
                duration: secs(2.0),
                ..piece
            },
        );
        let size = FrameSize::new(320, 192);
        let frames: Vec<_> = ffmpeg
            .preview(&held, Duration::ZERO, size, (30, 1))
            .unwrap()
            .map(|frame| frame.bgra)
            .collect();
        assert!((239..=241).contains(&frames.len()), "{}", frames.len());
        let still = &frames[0];
        assert!(
            frames[1..59].iter().all(|frame| {
                let far = frame.iter().zip(still.iter());
                far.map(|(a, b)| a.abs_diff(*b)).max().unwrap() < 6
            }),
            "the held frame moved"
        );
        let (_, heard) = seen_and_heard(&ffmpeg, &held);
        // 14.6 s of the source, 10 s in, 2 s later.
        assert_eq!(heard.len(), 1, "{heard:?}");
        assert!((heard[0] - 6.6).abs() < 0.1, "{heard:?}");
        let light = |x: u32| i32::from(still[((320 * 96 + x) * 4) as usize]);
        assert!(light(160) > light(10) + 60, "the flash is not there");
        // Across the patch's left edge.
        light(126) - light(114)
    };
    let (sharp, soft) = (edge(false), edge(true));
    assert!(sharp > 120, "{sharp}");
    assert!(soft < sharp / 2, "{soft} of {sharp}");
    let _ = std::fs::remove_dir_all(&dir);
}
