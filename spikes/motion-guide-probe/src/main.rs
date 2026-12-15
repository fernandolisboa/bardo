//! motion-guide-probe: draws a motion guide from a JSON scene, frame by
//! frame as raw RGB on standard output, the way the reference engine's
//! film executables do, so the same ffmpeg command encodes both.
//!
//! motion-guide-probe info <scene.json>
//! motion-guide-probe render <scene.json> [--renderer gpu|cpu] [--fallback]
//!     [--pass guide|clean|wire|depth|ids] [--size 1920x1080]
//!     [--first N] [--count N] [--workers N]

mod cpu;
mod gpu;
mod scene;

use anyhow::{Context, Result, bail};
use scene::{Constants, Film, Pass, Triangle};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::sync_channel;

struct Args {
    scene: PathBuf,
    gpu: bool,
    fallback: bool,
    pass: Pass,
    width: u32,
    height: u32,
    first: u32,
    count: Option<u32>,
    workers: usize,
}

fn parse(mut it: impl Iterator<Item = String>) -> Result<Args> {
    let scene = PathBuf::from(it.next().context("name a scene file")?);
    let mut a = Args {
        scene,
        gpu: true,
        fallback: false,
        pass: Pass::Guide,
        width: 1920,
        height: 1080,
        first: 0,
        count: None,
        workers: 4,
    };
    while let Some(flag) = it.next() {
        let mut val = || it.next().with_context(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--renderer" => {
                a.gpu = match val()?.as_str() {
                    "gpu" => true,
                    "cpu" => false,
                    _ => bail!("--renderer is gpu or cpu"),
                }
            }
            "--fallback" => a.fallback = true,
            "--pass" => a.pass = Pass::parse(&val()?)?,
            "--size" => {
                let v = val()?;
                let (w, h) = v.split_once('x').context("--size is WIDTHxHEIGHT")?;
                a.width = w.parse()?;
                a.height = h.parse()?;
                anyhow::ensure!(
                    (16..=4096).contains(&a.width) && (16..=4096).contains(&a.height),
                    "size 16 to 4096"
                );
            }
            "--first" => a.first = val()?.parse()?,
            "--count" => a.count = Some(val()?.parse()?),
            "--workers" => a.workers = val()?.parse::<usize>()?.clamp(1, 64),
            _ => bail!("unknown flag {flag}"),
        }
    }
    Ok(a)
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("info") => info(PathBuf::from(args.next().context("name a scene file")?)),
        Some("render") => render(parse(args)?),
        _ => bail!("usage: motion-guide-probe info|render <scene.json> [flags]"),
    }
}

fn info(path: PathBuf) -> Result<()> {
    let film = Film::load(&path)?;
    let mut most = 0;
    for f in 0..film.frames {
        most = most.max(film.sample(f, Pass::Guide, 1920, 1080)?.1.len());
    }
    let shots: Vec<_> = film
        .scene
        .shots
        .iter()
        .map(|s| serde_json::json!({"name": s.name, "frames": s.frames}))
        .collect();
    let out = serde_json::json!({
        "fps": film.scene.fps,
        "frames": film.frames,
        "shots": shots,
        "shapes": film.scene.shapes.len(),
        "most_triangles": most,
    });
    println!("{out}");
    Ok(())
}

fn render(a: Args) -> Result<()> {
    let film = Film::load(&a.scene)?;
    let count = a.count.unwrap_or(film.frames.saturating_sub(a.first));
    anyhow::ensure!(
        count >= 1 && a.first + count <= film.frames,
        "frame range outside the film"
    );
    let workers = a.workers.min(count as usize).max(1);
    let (w, h) = (a.width, a.height);
    // Frames go out in order through one writer thread.
    let (to_writer, from_render) = sync_channel::<Vec<u8>>(4);
    let writer = std::thread::spawn(move || -> Result<()> {
        let mut out = std::io::stdout().lock();
        for frame in from_render {
            out.write_all(&frame).context("writing a frame")?;
        }
        out.flush()?;
        Ok(())
    });
    let result = std::thread::scope(|s| -> Result<()> {
        if a.gpu {
            let mut gpu = gpu::Gpu::new(w, h, a.fallback)?;
            eprintln!("Hardware adapter: {} (Rust wgpu renderer)", gpu.adapter);
            // Workers sample the scene; this thread draws in order.
            let (tx, rx) = sync_channel::<(u32, Result<(Constants, Vec<Triangle>)>)>(workers * 2);
            for id in 0..workers as u32 {
                let tx = tx.clone();
                let film = &film;
                s.spawn(move || {
                    let mut i = id;
                    while i < count {
                        if tx
                            .send((i, film.sample(a.first + i, a.pass, w, h)))
                            .is_err()
                        {
                            return;
                        }
                        i += workers as u32;
                    }
                });
            }
            drop(tx);
            let mut waiting = BTreeMap::new();
            let mut next = 0;
            for (i, frame) in rx {
                waiting.insert(i, frame?);
                while let Some((cam, tris)) = waiting.remove(&next) {
                    let mut rgb = Vec::new();
                    gpu.frame(&cam, &tris, &mut rgb)?;
                    to_writer.send(rgb).context("the writer stopped")?;
                    next += 1;
                }
            }
        } else {
            eprintln!("Hardware adapter: CPU (Rust software renderer, {workers} workers)");
            let (tx, rx) = sync_channel::<(u32, Result<Vec<u8>>)>(workers * 2);
            for id in 0..workers as u32 {
                let tx = tx.clone();
                let film = &film;
                s.spawn(move || {
                    let mut raster = cpu::Raster::new(w, h);
                    let mut i = id;
                    while i < count {
                        let frame = film.sample(a.first + i, a.pass, w, h).map(|(cam, tris)| {
                            raster.frame(&cam, &tris);
                            raster.rgb.clone()
                        });
                        if tx.send((i, frame)).is_err() {
                            return;
                        }
                        i += workers as u32;
                    }
                });
            }
            drop(tx);
            let mut waiting = BTreeMap::new();
            let mut next = 0;
            for (i, frame) in rx {
                waiting.insert(i, frame?);
                while let Some(rgb) = waiting.remove(&next) {
                    to_writer.send(rgb).context("the writer stopped")?;
                    next += 1;
                }
            }
        }
        Ok(())
    });
    drop(to_writer);
    let wrote = writer
        .join()
        .map_err(|_| anyhow::anyhow!("the writer panicked"))?;
    result?;
    wrote
}
