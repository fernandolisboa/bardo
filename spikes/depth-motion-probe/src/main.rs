//! depth-motion-probe: for every still, the motion Bardo has today and the
//! same motion with a parallax from the depth model, drawn two ways
//! (ffmpeg's `displace`, a mesh in tiny-skia), each clip timed.
//!
//!     depth-motion-probe --models DIR --stills DIR --ffmpeg PATH --out DIR
//!         [--motions zoom_in,pan_right] [--methods zoom,displace,mesh]
//!         [--seconds 5] [--fps 30] [--scale 1] [--parallax 0.06]
//!         [--cell 16] [--blur 0] [--dilate 0] [--only NAME] [--cpu] [--report FILE]
//!
//! Writes `<still>-<motion>-<method>.mp4`, `<still>-depth.png` and a JSON
//! report of the times and the depth model's numbers.

mod ffmpeg;
mod mesh;
mod picture;
mod warp;

use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use bardo_domain::{Motion, MotionKind, MotionStrength};
use bardo_vision::{OnnxVision, Wanted};
use serde::Serialize;

use crate::warp::{Large, Parallax};

struct Args {
    models: PathBuf,
    stills: PathBuf,
    ffmpeg: PathBuf,
    out: PathBuf,
    motions: Vec<MotionKind>,
    methods: Vec<String>,
    seconds: f64,
    fps: u32,
    scale: f64,
    parallax: f64,
    cell: u32,
    blur: f64,
    dilate: usize,
    only: Option<String>,
    wanted: Wanted,
    report: Option<PathBuf>,
}

fn parse() -> Result<Args> {
    let mut args = Args {
        models: PathBuf::new(),
        stills: PathBuf::new(),
        ffmpeg: PathBuf::from("ffmpeg"),
        out: PathBuf::from("out"),
        motions: vec![MotionKind::ZoomIn, MotionKind::PanRight],
        methods: ["zoom", "displace", "mesh"].map(str::to_owned).to_vec(),
        seconds: 5.0,
        fps: 30,
        scale: 1.0,
        parallax: 0.06,
        cell: 16,
        blur: 0.0,
        dilate: 0,
        only: None,
        wanted: Wanted::Gpu,
        report: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut value = || it.next().with_context(|| format!("{flag} wants a value"));
        match flag.as_str() {
            "--models" => args.models = value()?.into(),
            "--stills" => args.stills = value()?.into(),
            "--ffmpeg" => args.ffmpeg = value()?.into(),
            "--out" => args.out = value()?.into(),
            "--motions" => {
                args.motions = value()?
                    .split(',')
                    .map(|code| code.parse().map_err(|_| anyhow::anyhow!("motion {code}")))
                    .collect::<Result<_>>()?
            }
            "--methods" => args.methods = value()?.split(',').map(str::to_owned).collect(),
            "--seconds" => args.seconds = value()?.parse()?,
            "--fps" => args.fps = value()?.parse()?,
            "--scale" => args.scale = value()?.parse()?,
            "--parallax" => args.parallax = value()?.parse()?,
            "--cell" => args.cell = value()?.parse()?,
            "--blur" => args.blur = value()?.parse()?,
            "--dilate" => args.dilate = value()?.parse()?,
            "--only" => args.only = Some(value()?),
            "--cpu" => args.wanted = Wanted::Cpu,
            "--report" => args.report = Some(value()?.into()),
            other => bail!("unknown argument {other}"),
        }
    }
    if args.models.as_os_str().is_empty() || args.stills.as_os_str().is_empty() {
        bail!("--models and --stills are needed");
    }
    Ok(args)
}

#[derive(Serialize)]
struct ClipReport {
    motion: String,
    method: String,
    file: String,
    /// Wall time to make and encode the clip, preparation included.
    ms: u128,
    /// For `displace`: writing the maps. For `mesh`: building it.
    prepare_ms: u128,
    /// For `mesh`: drawing alone, every frame.
    draw_ms: Option<u128>,
    triangles: Option<usize>,
}

#[derive(Serialize)]
struct StillReport {
    still: String,
    width: u32,
    height: u32,
    /// Loading the depth model and running it once.
    depth_ms: u128,
    /// Where the depth model ran.
    device: String,
    depth: picture::DepthStats,
    /// Framing the still at twice the output's size (for the mesh's texture
    /// and the maps; ffmpeg frames it for itself in the other two).
    frame_ms: u128,
    clips: Vec<ClipReport>,
}

#[derive(Serialize)]
struct Report {
    os: &'static str,
    threads: usize,
    seconds: f64,
    fps: u32,
    parallax: f64,
    cell: u32,
    /// Sigma of the blur on the depth map, in the model's pixels.
    blur: f64,
    /// Radius of the dilation of near depth, in the model's pixels.
    dilate: usize,
    stills: Vec<StillReport>,
}

fn stills(dir: &Path, only: Option<&str>) -> Result<Vec<PathBuf>> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .with_context(|| format!("reading {}", dir.display()))?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| {
            matches!(
                p.extension().and_then(|e| e.to_str()),
                Some("jpg" | "jpeg" | "png")
            )
        })
        .filter(|p| only.is_none_or(|name| stem(p).contains(name)))
        .collect();
    found.sort();
    Ok(found)
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The offset maps `displace` reads at full strength, and a neutral one
/// (no offset) to fade from.
fn write_maps(
    parallax: &Parallax,
    depth: &picture::Depth,
    large: Large,
    dir: &Path,
    name: &str,
) -> Result<[PathBuf; 3]> {
    let (w, h) = (large.width as u32, large.height as u32);
    let mut xmap = image::GrayImage::new(w, h);
    let mut ymap = image::GrayImage::new(w, h);
    let mut clamped = 0u64;
    for y in 0..h {
        for x in 0..w {
            let q = (f64::from(x) + 0.5, f64::from(y) + 0.5);
            let near = f64::from(depth.at(q.0, q.1, (large.width, large.height)));
            let (dx, dy) = parallax.backward(q, near, large);
            let byte = |d: f64, clamped: &mut u64| {
                let v = (128.0 + d).round();
                if !(0.0..=255.0).contains(&v) {
                    *clamped += 1;
                }
                v.clamp(0.0, 255.0) as u8
            };
            xmap.put_pixel(x, y, image::Luma([byte(dx, &mut clamped)]));
            ymap.put_pixel(x, y, image::Luma([byte(dy, &mut clamped)]));
        }
    }
    if clamped > 0 {
        eprintln!("{name}: {clamped} offsets past displace's range were clamped");
    }
    let neutral = image::GrayImage::from_pixel(w, h, image::Luma([128]));
    let paths = [
        dir.join(format!("{name}-xmap.png")),
        dir.join(format!("{name}-ymap.png")),
        dir.join(format!("{name}-neutral.png")),
    ];
    for (picture, path) in [xmap, ymap, neutral].iter().zip(&paths) {
        save_fast(picture, path)?;
    }
    Ok(paths)
}

/// PNG with the fastest compression: these are read back at once.
fn save_fast(picture: &image::GrayImage, path: &Path) -> Result<()> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    picture.write_with_encoder(PngEncoder::new_with_quality(
        file,
        CompressionType::Fast,
        FilterType::NoFilter,
    ))?;
    Ok(())
}

fn main() -> Result<()> {
    let args = parse()?;
    std::fs::create_dir_all(&args.out)?;
    let scratch = args.out.join("scratch");
    std::fs::create_dir_all(&scratch)?;
    let vision = OnnxVision::new(&args.models, args.wanted);
    let frames = (args.seconds * f64::from(args.fps)).round() as u32;
    if frames < 2 {
        bail!("a clip needs at least two frames");
    }
    let mut report = Report {
        os: std::env::consts::OS,
        threads: std::thread::available_parallelism().map_or(1, |n| n.get()),
        seconds: args.seconds,
        fps: args.fps,
        parallax: args.parallax,
        cell: args.cell,
        blur: args.blur,
        dilate: args.dilate,
        stills: Vec::new(),
    };
    for path in stills(&args.stills, args.only.as_deref())? {
        let name = stem(&path);
        let still = picture::load(&path)?;
        let size = picture::output_size(&still, args.scale);
        let started = Instant::now();
        let framed = picture::framed(&still, size.0, size.1);
        let depth = picture::depth(&vision, &framed)?
            .dilated(args.dilate)
            .blurred(args.blur);
        let depth_ms = started.elapsed().as_millis();
        depth
            .picture(size.0, size.1)
            .save(args.out.join(format!("{name}-depth.png")))?;
        let started = Instant::now();
        let large_picture = picture::framed(&still, size.0 * 2, size.1 * 2);
        let frame_ms = started.elapsed().as_millis();
        let large = Large {
            width: f64::from(size.0 * 2),
            height: f64::from(size.1 * 2),
        };
        eprintln!(
            "{name}: {}×{}, depth {depth_ms} ms, spread {:.2}",
            size.0, size.1, depth.stats.spread
        );
        let mut clips = Vec::new();
        for &kind in &args.motions {
            let motion = Motion::new(kind, MotionStrength::Medium);
            let parallax = Parallax {
                motion,
                amount: args.parallax,
            };
            for method in &args.methods {
                let file = format!("{name}-{}-{method}.mp4", kind.code());
                let out = args.out.join(&file);
                let started = Instant::now();
                let (mut prepare_ms, mut draw_ms, mut triangles) = (0, None, None);
                match method.as_str() {
                    "zoom" => ffmpeg::zoom_still(
                        &args.ffmpeg,
                        &path,
                        motion,
                        frames,
                        size,
                        args.fps,
                        &out,
                    )?,
                    "displace" => {
                        let maps = write_maps(&parallax, &depth, large, &scratch, &name)?;
                        prepare_ms = started.elapsed().as_millis();
                        ffmpeg::displace(
                            &args.ffmpeg,
                            &path,
                            [&maps[0], &maps[1], &maps[2]],
                            motion,
                            frames,
                            size,
                            args.fps,
                            &out,
                        )?;
                    }
                    "mesh" => {
                        let mesh = mesh::Mesh::new(&large_picture, &depth, args.cell)?;
                        triangles = Some(mesh.triangles());
                        prepare_ms = started.elapsed().as_millis();
                        let mut encoder =
                            ffmpeg::Encoder::start(&args.ffmpeg, size, args.fps, &out)?;
                        let mut frame =
                            tiny_skia::Pixmap::new(size.0, size.1).context("output frame")?;
                        let mut drawing = 0u128;
                        let span = f64::from(frames.saturating_sub(1).max(1));
                        for n in 0..frames {
                            let t = Instant::now();
                            mesh.draw(&parallax, f64::from(n) / span, &mut frame);
                            drawing += t.elapsed().as_millis();
                            encoder.frame(frame.data())?;
                        }
                        encoder.finish()?;
                        draw_ms = Some(drawing);
                    }
                    other => bail!("unknown method {other}"),
                }
                let ms = started.elapsed().as_millis();
                eprintln!("  {file}: {ms} ms");
                clips.push(ClipReport {
                    motion: kind.code().to_owned(),
                    method: method.clone(),
                    file,
                    ms,
                    prepare_ms,
                    draw_ms,
                    triangles,
                });
            }
        }
        report.stills.push(StillReport {
            still: name,
            width: size.0,
            height: size.1,
            depth_ms,
            device: depth.device.clone(),
            depth: depth.stats.clone(),
            frame_ms,
            clips,
        });
    }
    let _ = std::fs::remove_dir_all(&scratch);
    let json = serde_json::to_string_pretty(&report)?;
    match &args.report {
        Some(path) => std::fs::write(path, json)?,
        None => println!("{json}"),
    }
    Ok(())
}
