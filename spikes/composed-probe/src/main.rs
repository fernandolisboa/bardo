//! composed-probe: draws the `comparison` and `timeline` designs three
//! ways at 1080 × 1920 and 1920 × 1080, times them, and writes clips and
//! sample frames. See docs/spikes/composed-scenes.md.
//!
//! Usage: composed-probe bench --out DIR [--ffmpeg PATH] [--seconds 4]
//!        [--fps 30] [--threads N] [--ways skia,ass,vello]

mod ass;
mod encode;
mod raster;
mod scene;
#[cfg(feature = "skia")]
mod skia;
#[cfg(any(feature = "harfrust", feature = "rustybuzz"))]
mod text;

#[cfg(all(
    any(feature = "skia", feature = "vello"),
    not(any(feature = "harfrust", feature = "rustybuzz"))
))]
compile_error!("the frame ways want a shaper: the harfrust or rustybuzz feature");
#[cfg(feature = "vello")]
mod vello;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use anyhow::{Context, bail};
use serde::Serialize;

use scene::{Design, Lang, Sample, Shape};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Way {
    Skia,
    Ass,
    Vello,
}

impl Way {
    fn parse(name: &str) -> Option<Self> {
        match name {
            "skia" => Some(Self::Skia),
            "ass" => Some(Self::Ass),
            "vello" => Some(Self::Vello),
            _ => None,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Skia => "skia",
            Self::Ass => "ass",
            Self::Vello => "vello",
        }
    }
}

struct Options {
    out: PathBuf,
    ffmpeg: PathBuf,
    seconds: f64,
    fps: u32,
    threads: usize,
    ways: Vec<Way>,
}

#[derive(Serialize)]
struct Measure {
    way: Way,
    design: Design,
    shape: Shape,
    frames: usize,
    /// Drawing every frame into memory, one thread (way 2: ffmpeg drawing
    /// the script over the ground, decoded once, to a null output; ffmpeg's
    /// own threads and start included).
    draw_s: f64,
    draw_fps: f64,
    /// vello_cpu's own worker threads (way 3 only), drawing alone.
    draw_mt_s: Option<f64>,
    /// The finished clip: drawing, piping and encoding, one drawing thread.
    clip_s: f64,
    clip_fps: f64,
    /// Drawing alone with frames on `threads` threads (ways 1, 3).
    draw_parallel_s: Option<f64>,
    /// The finished clip with frames drawn on `threads` threads (ways 1, 3).
    clip_parallel_s: Option<f64>,
    threads: usize,
    clip_bytes: u64,
}

#[derive(Serialize)]
struct Report {
    os: &'static str,
    cpus: usize,
    encoder: String,
    seconds: f64,
    fps: u32,
    /// Piping one plain frame `frames` times to ffmpeg and encoding it:
    /// what the pipe and the encoder cost without any drawing, per shape.
    encode_only_s: BTreeMap<String, f64>,
    runs: Vec<Measure>,
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("bench") => bench(options(&args[1..])?),
        _ => bail!(
            "usage: composed-probe bench --out DIR [--ffmpeg PATH] [--seconds 4] [--fps 30] [--threads N] [--ways skia,ass,vello]"
        ),
    }
}

fn options(args: &[String]) -> anyhow::Result<Options> {
    let mut o = Options {
        out: PathBuf::from("out"),
        ffmpeg: PathBuf::from("ffmpeg"),
        seconds: 4.0,
        fps: 30,
        threads: std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2)
            .min(4),
        ways: vec![Way::Skia, Way::Ass, Way::Vello],
    };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it.next().with_context(|| format!("{flag} wants a value"))?;
        match flag.as_str() {
            "--out" => o.out = value.into(),
            "--ffmpeg" => o.ffmpeg = value.into(),
            "--seconds" => o.seconds = value.parse()?,
            "--fps" => o.fps = value.parse()?,
            "--threads" => o.threads = value.parse()?,
            "--ways" => {
                o.ways = value
                    .split(',')
                    .map(|w| Way::parse(w).with_context(|| format!("unknown way {w}")))
                    .collect::<anyhow::Result<_>>()?
            }
            _ => bail!("unknown flag {flag}"),
        }
    }
    // Commands run in a work folder, so a relative path to ffmpeg would
    // be read from there.
    if o.ffmpeg.components().count() > 1 {
        o.ffmpeg = std::path::absolute(&o.ffmpeg)?;
    }
    Ok(o)
}

fn raster(
    way: Way,
    (w, h): (u32, u32),
    vello_threads: u16,
) -> anyhow::Result<Box<dyn raster::Raster>> {
    let _ = (vello_threads, w, h);
    match way {
        #[cfg(feature = "skia")]
        Way::Skia => Ok(Box::new(skia::Skia::new(w, h)?)),
        #[cfg(feature = "vello")]
        Way::Vello => Ok(Box::new(vello::Vello::new(w, h, vello_threads)?)),
        _ => bail!("{} is not built in (features)", way.name()),
    }
}

fn frame_time(i: usize, fps: u32) -> f64 {
    i as f64 / fps as f64
}

/// The frames shown in the report: an item or event halfway into its
/// entry, and the settled end.
fn sample_frames(sample: &Sample, o: &Options) -> Vec<usize> {
    let cue_at = |k: usize| match &sample.description {
        scene::Description::Comparison { items, .. } => {
            sample.words.time(items[k.min(items.len() - 1)].cue)
        }
        scene::Description::Timeline { events, .. } => {
            sample.words.time(events[k.min(events.len() - 1)].cue)
        }
    };
    let mid = cue_at(1) + scene::ENTER * 0.4;
    let last = o.seconds - 1.0 / o.fps as f64;
    vec![
        (mid * o.fps as f64).round() as usize,
        (last * o.fps as f64).floor() as usize,
    ]
}

fn bench(o: Options) -> anyhow::Result<()> {
    std::fs::create_dir_all(o.out.join("frames"))?;
    std::fs::create_dir_all(o.out.join("clips"))?;
    let encoder = encode::encoder(&o.ffmpeg)?;
    let frames = (o.seconds * o.fps as f64).round() as usize;
    let mut report = Report {
        os: std::env::consts::OS,
        cpus: std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1),
        encoder: encoder.clone(),
        seconds: o.seconds,
        fps: o.fps,
        encode_only_s: BTreeMap::new(),
        runs: Vec::new(),
    };
    let work = o.out.join("work");
    std::fs::create_dir_all(work.join("fonts"))?;
    for font in scene::FontId::ALL {
        let name = match font {
            scene::FontId::Anton => "Anton-Regular.ttf",
            scene::FontId::Poppins => "Poppins-Bold.ttf",
        };
        std::fs::write(work.join("fonts").join(name), font.bytes())?;
    }
    for shape in [Shape::Portrait, Shape::Landscape] {
        let size = shape.size();
        std::fs::write(
            work.join(format!("ground-{}.png", shape.name())),
            ass::ground_png(size)?,
        )?;
        // The pipe and the encoder alone: one plain frame written 120 times.
        let plain = vec![40u8; (size.0 * size.1 * 4) as usize];
        let start = Instant::now();
        let mut pipe = encode::Pipe::start(
            &o.ffmpeg,
            size,
            o.fps,
            &encoder,
            Some(&work.join("encode-only.mp4")),
        )?;
        for _ in 0..frames {
            pipe.write(&plain)?;
        }
        pipe.finish()?;
        report
            .encode_only_s
            .insert(shape.name().into(), start.elapsed().as_secs_f64());
        for design in [Design::Comparison, Design::Timeline] {
            for &way in &o.ways {
                eprintln!("{} {} {}", way.name(), design.name(), shape.name());
                let m = match way {
                    Way::Ass => bench_ass(&o, &work, design, shape, frames, &encoder)?,
                    _ => bench_frames(&o, way, design, shape, frames, &encoder)?,
                };
                eprintln!("  draw {:.1} fps, clip {:.2} s", m.draw_fps, m.clip_s);
                report.runs.push(m);
            }
        }
    }
    std::fs::write(
        o.out.join(format!("results-{}.json", std::env::consts::OS)),
        serde_json::to_vec_pretty(&report)?,
    )?;
    Ok(())
}

fn bench_frames(
    o: &Options,
    way: Way,
    design: Design,
    shape: Shape,
    frames: usize,
    encoder: &str,
) -> anyhow::Result<Measure> {
    let size = shape.size();
    let name = format!("{}-{}-{}", way.name(), design.name(), shape.name());
    // Sample frames in both languages.
    for lang in [Lang::PtBr, Lang::EnUs] {
        let sample = scene::sample(design, lang, o.seconds);
        let mut r = raster(way, size, 0)?;
        for i in sample_frames(&sample, o) {
            let ops = scene::frame(r.measure(), &sample, size, frame_time(i, o.fps));
            let png = encode::png(size.0, size.1, r.draw(&ops))?;
            std::fs::write(
                o.out
                    .join("frames")
                    .join(format!("{name}-{}-f{i:03}.png", lang.name())),
                png,
            )?;
        }
    }
    let sample = scene::sample(design, Lang::PtBr, o.seconds);
    // Drawing alone, one thread (the renderer made first, as a job would).
    let mut r = raster(way, size, 0)?;
    let start = Instant::now();
    for i in 0..frames {
        let ops = scene::frame(r.measure(), &sample, size, frame_time(i, o.fps));
        std::hint::black_box(r.draw(&ops));
    }
    let draw_s = start.elapsed().as_secs_f64();
    let draw_mt_s = if way == Way::Vello {
        let mut r = raster(way, size, 3)?;
        let start = Instant::now();
        for i in 0..frames {
            let ops = scene::frame(r.measure(), &sample, size, frame_time(i, o.fps));
            std::hint::black_box(r.draw(&ops));
        }
        Some(start.elapsed().as_secs_f64())
    } else {
        None
    };
    // The clip, one drawing thread.
    let clip = o.out.join("clips").join(format!("{name}.mp4"));
    let start = Instant::now();
    let mut pipe = encode::Pipe::start(&o.ffmpeg, size, o.fps, encoder, Some(&clip))?;
    let mut r = raster(way, size, 0)?;
    for i in 0..frames {
        let ops = scene::frame(r.measure(), &sample, size, frame_time(i, o.fps));
        pipe.write(r.draw(&ops))?;
    }
    pipe.finish()?;
    let clip_s = start.elapsed().as_secs_f64();
    // Drawing alone, frames on several threads.
    let start = Instant::now();
    parallel_frames(way, &sample, size, o.fps, frames, o.threads, None)?;
    let draw_parallel_s = start.elapsed().as_secs_f64();
    // The clip, frames drawn on several threads and written in order.
    let parallel = o.out.join("work").join(format!("{name}-parallel.mp4"));
    let start = Instant::now();
    let mut pipe = encode::Pipe::start(&o.ffmpeg, size, o.fps, encoder, Some(&parallel))?;
    parallel_frames(
        way,
        &sample,
        size,
        o.fps,
        frames,
        o.threads,
        Some(&mut pipe),
    )?;
    pipe.finish()?;
    let clip_parallel_s = start.elapsed().as_secs_f64();
    Ok(Measure {
        way,
        design,
        shape,
        frames,
        draw_s,
        draw_fps: frames as f64 / draw_s,
        draw_mt_s,
        clip_s,
        clip_fps: frames as f64 / clip_s,
        draw_parallel_s: Some(draw_parallel_s),
        clip_parallel_s: Some(clip_parallel_s),
        threads: o.threads,
        clip_bytes: std::fs::metadata(&clip)?.len(),
    })
}

fn parallel_frames(
    way: Way,
    sample: &Sample,
    size: (u32, u32),
    fps: u32,
    frames: usize,
    threads: usize,
    mut pipe: Option<&mut encode::Pipe>,
) -> anyhow::Result<()> {
    let threads = threads.max(1);
    std::thread::scope(|s| -> anyhow::Result<()> {
        let (tx, rx) = std::sync::mpsc::sync_channel::<(usize, Vec<u8>)>(threads * 2);
        for k in 0..threads {
            let tx = tx.clone();
            s.spawn(move || {
                let Ok(mut r) = raster(way, size, 0) else {
                    return;
                };
                for i in (k..frames).step_by(threads) {
                    let ops = scene::frame(r.measure(), sample, size, frame_time(i, fps));
                    if tx.send((i, r.draw(&ops).to_vec())).is_err() {
                        return;
                    }
                }
            });
        }
        drop(tx);
        let mut pending = BTreeMap::new();
        let mut next = 0;
        for (i, bytes) in rx {
            pending.insert(i, bytes);
            while let Some(bytes) = pending.remove(&next) {
                if let Some(pipe) = pipe.as_deref_mut() {
                    pipe.write(&bytes)?;
                }
                next += 1;
            }
        }
        anyhow::ensure!(next == frames, "only {next} of {frames} frames were drawn");
        Ok(())
    })
}

fn bench_ass(
    o: &Options,
    work: &Path,
    design: Design,
    shape: Shape,
    frames: usize,
    encoder: &str,
) -> anyhow::Result<Measure> {
    let size = shape.size();
    let name = format!("ass-{}-{}", design.name(), shape.name());
    let ground = format!("ground-{}.png", shape.name());
    let input = |cmd: &mut Command, script: &str| {
        cmd.current_dir(work)
            .args(["-hide_banner", "-y", "-i", &ground])
            .args([
                "-vf",
                &format!(
                    "{}subtitles=filename={script}:fontsdir=fonts",
                    still(frames, o.fps)
                ),
            ])
            .args(["-frames:v", &frames.to_string()]);
    };
    for lang in [Lang::PtBr, Lang::EnUs] {
        let sample = scene::sample(design, lang, o.seconds);
        let script = format!("{name}-{}.ass", lang.name());
        std::fs::write(
            work.join(&script),
            ass::script(&sample, size, o.seconds, o.fps),
        )?;
        let picks = sample_frames(&sample, o);
        let select = picks
            .iter()
            .map(|i| format!("eq(n\\,{i})"))
            .collect::<Vec<_>>()
            .join("+");
        let mut cmd = Command::new(&o.ffmpeg);
        cmd.current_dir(work)
            .args(["-hide_banner", "-y", "-i", &ground])
            .args([
                "-vf",
                &format!(
                    "{}subtitles=filename={script}:fontsdir=fonts,select='{select}'",
                    still(frames, o.fps)
                ),
            ])
            .args(["-fps_mode", "passthrough", "pick-%d.png"]);
        encode::run(&mut cmd)?;
        for (k, i) in picks.iter().enumerate() {
            std::fs::rename(
                work.join(format!("pick-{}.png", k + 1)),
                o.out
                    .join("frames")
                    .join(format!("{name}-{}-f{i:03}.png", lang.name())),
            )?;
        }
    }
    let sample = scene::sample(design, Lang::PtBr, o.seconds);
    let script = format!("{name}-pt-BR.ass");
    // Drawing alone: libass over the ground, nothing encoded.
    let start = Instant::now();
    std::fs::write(
        work.join(&script),
        ass::script(&sample, size, o.seconds, o.fps),
    )?;
    let mut cmd = Command::new(&o.ffmpeg);
    input(&mut cmd, &script);
    encode::run(cmd.args(["-f", "null", "-"]))?;
    let draw_s = start.elapsed().as_secs_f64();
    // The clip.
    let clip = o.out.join("clips").join(format!("{name}.mp4"));
    let start = Instant::now();
    std::fs::write(
        work.join(&script),
        ass::script(&sample, size, o.seconds, o.fps),
    )?;
    let mut cmd = Command::new(&o.ffmpeg);
    input(&mut cmd, &script);
    encode::run(
        cmd.args(encode::encode_args(encoder))
            .arg(std::path::absolute(&clip)?),
    )?;
    let clip_s = start.elapsed().as_secs_f64();
    Ok(Measure {
        way: Way::Ass,
        design,
        shape,
        frames,
        draw_s,
        draw_fps: frames as f64 / draw_s,
        draw_mt_s: None,
        clip_s,
        clip_fps: frames as f64 / clip_s,
        draw_parallel_s: None,
        clip_parallel_s: None,
        threads: 1,
        clip_bytes: std::fs::metadata(&clip)?.len(),
    })
}

/// The filter that turns the still ground, decoded once, into `frames`
/// frames at `fps`.
fn still(frames: usize, fps: u32) -> String {
    format!(
        "loop=loop={}:size=1:start=0,setpts=N/{fps}/TB,",
        frames.saturating_sub(1)
    )
}
