//! The spike's program (issue #484). See docs/spikes/html-scenes.md.

mod browser;
mod cdp;
mod film;
mod hostile;
mod scene;

use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::Context;
use serde_json::{Value, json};

use browser::{Browser, Guards};
use film::Picture;
use scene::Scene;

/// The times, in seconds, a scene is looked at.
const LOOKS: [f64; 6] = [0.5, 1.5, 2.5, 3.5, 4.3, 4.9];

const USAGE: &str = "html-scenes-probe COMMAND [--option value]…
  find      browsers installed in their usual places
  stills    six frames and the faults of each scene: --out, --pages, --only
  clips     every scene as a clip: --out, --pages, --only, --ffmpeg, --tabs
  bench     time per clip by tabs and picture format: --out, --ffmpeg
  jumps     every frame in order, then in leaps: which come out wrong: --out
  hostile   pages that reach out, under each guard: --out
  compare   the pixels of two folders of stills: --a, --b
Every command but find and compare takes --browser, the browser's program.";

struct Options(Vec<String>);

impl Options {
    fn get(&self, name: &str) -> Option<&str> {
        let at = self.0.iter().position(|one| one == name)?;
        self.0.get(at + 1).map(String::as_str)
    }
    fn path(&self, name: &str) -> anyhow::Result<PathBuf> {
        Ok(self
            .get(name)
            .with_context(|| format!("{name} is missing"))?
            .into())
    }
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_default();
    let options = Options(args.collect());
    match command.as_str() {
        "find" => {
            for (name, path) in browser::find() {
                println!("{name}\t{}", path.display());
            }
            Ok(())
        }
        "stills" => stills(&options),
        "clips" => clips(&options),
        "bench" => bench(&options),
        "jumps" => jumps(&options),
        "hostile" => hostile::run(&options.path("--browser")?, &options.path("--out")?),
        "compare" => compare(&options.path("--a")?, &options.path("--b")?),
        _ => anyhow::bail!("{USAGE}"),
    }
}

fn scenes(options: &Options) -> anyhow::Result<Vec<Scene>> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenes");
    let mut scenes = Scene::load(&folder, options.get("--pages").unwrap_or("final"))?;
    if let Some(only) = options.get("--only") {
        scenes.retain(|scene| only.split(',').any(|id| scene.id.starts_with(id)));
    }
    Ok(scenes)
}

fn save(out: &Path, name: &str, value: &Value) -> anyhow::Result<()> {
    std::fs::write(out.join(name), serde_json::to_string_pretty(value)?)?;
    Ok(())
}

fn stills(options: &Options) -> anyhow::Result<()> {
    let out = options.path("--out")?;
    std::fs::create_dir_all(&out)?;
    let mut browser = Browser::start(&options.path("--browser")?, Guards::ALL)?;
    println!("{} in {:?}", browser.version, browser.started_in);
    let mut results = Vec::new();
    for scene in scenes(options)? {
        let mut tab = film::open(&mut browser, &scene, Guards::ALL)?;
        let mut hashes = Vec::new();
        for (index, time) in LOOKS.into_iter().enumerate() {
            let png = film::frame(&mut tab, time, Picture::Png)?;
            hashes.push(film::hash(&film::pixels(&png)?.2));
            std::fs::write(out.join(format!("{}-{index}.png", scene.id)), png)?;
        }
        // The same frames again, last to first: the clock may jump anywhere.
        let mut again = Vec::new();
        for time in LOOKS.into_iter().rev() {
            let png = film::frame(&mut tab, time, Picture::Png)?;
            let hash = film::hash(&film::pixels(&png)?.2);
            let index = LOOKS.len() - 1 - again.len();
            if hash != hashes[index] {
                // Kept beside the first, to be looked at.
                std::fs::create_dir_all(out.join("again"))?;
                std::fs::write(out.join(format!("again/{}-{index}.png", scene.id)), png)?;
            }
            again.push(hash);
        }
        again.reverse();
        let faults = film::faults(&mut tab, &scene)?;
        println!("{} repeats: {}", scene.id, hashes == again);
        for fault in &faults {
            println!("  {fault}");
        }
        results.push(json!({ "scene": scene.id, "language": scene.language,
            "hashes": hashes, "repeats": hashes == again, "faults": faults,
            "refused": tab.refused }));
        tab.call("Page.close", json!({}))?;
    }
    let results = json!({ "browser": browser.version, "scenes": results });
    save(&out, "stills.json", &results)
}

/// Films the scene, and once more in a new browser if this one stopped
/// answering, which it does now and then.
fn patiently(
    program: &Path,
    browser: &mut Browser,
    scene: &Scene,
    tabs: usize,
    picture: Picture,
    encode: Option<(&Path, &Path)>,
) -> anyhow::Result<film::Filmed> {
    film::film(browser, scene, tabs, picture, encode).or_else(|error| {
        println!("{} filmed again in a new browser: {error}", scene.id);
        browser.kill();
        *browser = Browser::start(program, Guards::ALL)?;
        film::film(browser, scene, tabs, picture, encode)
    })
}

fn clips(options: &Options) -> anyhow::Result<()> {
    let out = options.path("--out")?;
    std::fs::create_dir_all(&out)?;
    let program = options.path("--browser")?;
    let ffmpeg = options.path("--ffmpeg")?;
    let tabs: usize = options.get("--tabs").unwrap_or("4").parse()?;
    let mut browser = Browser::start(&program, Guards::ALL)?;
    let mut results = Vec::new();
    for scene in scenes(options)? {
        let clip = out.join(format!("{}.mp4", scene.id));
        let encode = Some((ffmpeg.as_path(), clip.as_path()));
        let filmed = patiently(&program, &mut browser, &scene, tabs, Picture::Jpeg, encode)?;
        println!("{} {:.2} s", scene.id, filmed.total.as_secs_f64());
        results.push(json!({ "scene": scene.id, "shape": scene.shape,
            "seconds": filmed.total.as_secs_f64(), "opening": filmed.opening.as_secs_f64(),
            "frames": filmed.frames, "bytes": std::fs::metadata(&clip)?.len() }));
    }
    let results = json!({ "browser": browser.version, "tabs": tabs, "clips": results });
    save(&out, "clips.json", &results)
}

fn bench(options: &Options) -> anyhow::Result<()> {
    let out = options.path("--out")?;
    std::fs::create_dir_all(&out)?;
    let program = options.path("--browser")?;
    let ffmpeg = options.path("--ffmpeg")?;
    let started = Instant::now();
    let mut browser = Browser::start(&program, Guards::ALL)?;
    let first = started.elapsed();
    let mut results = Vec::new();
    for scene in scenes(options)? {
        for (name, picture) in [("png", Picture::Png), ("jpeg", Picture::Jpeg)] {
            for tabs in [1, 2, 4] {
                let clip = out.join("bench.mp4");
                let encode = Some((ffmpeg.as_path(), clip.as_path()));
                let taken = patiently(&program, &mut browser, &scene, tabs, picture, None)?;
                let clipped = patiently(&program, &mut browser, &scene, tabs, picture, encode)?;
                println!(
                    "{} {name} {tabs} tabs: pictures {:.2} s, clip {:.2} s",
                    scene.id,
                    taken.total.as_secs_f64(),
                    clipped.total.as_secs_f64()
                );
                results.push(json!({ "scene": scene.id, "picture": name, "tabs": tabs,
                    "pictures_seconds": taken.total.as_secs_f64(),
                    "clip_seconds": clipped.total.as_secs_f64(),
                    "opening_seconds": clipped.opening.as_secs_f64() }));
            }
        }
    }
    let results = json!({ "browser": browser.version, "start_seconds": first.as_secs_f64(),
        "runs": results });
    save(&out, "bench.json", &results)
}

/// Every frame of each scene in order, then again in leaps of the clock. A
/// frame that changed to the eye was taken before the page had drawn it.
fn jumps(options: &Options) -> anyhow::Result<()> {
    const LEAP: u32 = 67;
    let out = options.path("--out")?;
    std::fs::create_dir_all(&out)?;
    let mut browser = Browser::start(&options.path("--browser")?, Guards::ALL)?;
    let mut results = Vec::new();
    for scene in scenes(options)? {
        let frames = (scene.seconds * f64::from(film::FPS)).round() as u32;
        let mut tab = film::open(&mut browser, &scene, Guards::ALL)?;
        let mut take =
            |at: u32| film::frame(&mut tab, f64::from(at) / f64::from(film::FPS), Picture::Png);
        let ordered = (0..frames).map(&mut take).collect::<Result<Vec<_>, _>>()?;
        let mut wrong = Vec::new();
        for turn in 0..frames {
            let at = turn * LEAP % frames;
            let png = take(at)?;
            let first = &ordered[at as usize];
            if png != *first {
                let share = apart(&film::pixels(first)?.2, &film::pixels(&png)?.2).0;
                if share > 0.1 {
                    println!("{} frame {at}: {share:.2}% of pixels", scene.id);
                    std::fs::write(out.join(format!("{}-{at}-leap.png", scene.id)), &png)?;
                    std::fs::write(out.join(format!("{}-{at}-order.png", scene.id)), first)?;
                    wrong.push(json!({ "frame": at, "share": share }));
                }
            }
        }
        println!("{} wrong: {} of {frames}", scene.id, wrong.len());
        results.push(json!({ "scene": scene.id, "frames": frames, "wrong": wrong }));
        tab.call("Page.close", json!({}))?;
    }
    save(
        &out,
        "jumps.json",
        &json!({ "browser": browser.version, "scenes": results }),
    )
}

/// The share of pixels, in percent, that differ by over 10%, and the
/// largest difference.
fn apart(one: &[u8], two: &[u8]) -> (f64, u8) {
    let (one, two) = (one.as_chunks::<3>().0, two.as_chunks::<3>().0);
    let (mut far, mut most) = (0_u32, 0);
    for (p, q) in one.iter().zip(two) {
        let step = p.iter().zip(q).map(|(x, y)| x.abs_diff(*y)).max();
        let step = step.unwrap_or_default();
        most = most.max(step);
        far += u32::from(step > 25);
    }
    (f64::from(far) * 100.0 / one.len() as f64, most)
}

/// How far apart the same stills of two browsers or systems are.
fn compare(a: &Path, b: &Path) -> anyhow::Result<()> {
    let mut names: Vec<_> = std::fs::read_dir(a)?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".png") && name != "secret.png" && b.join(name).is_file())
        .collect();
    names.sort();
    anyhow::ensure!(!names.is_empty(), "no still is in both folders");
    let (mut same, mut worst_share, mut worst_step) = (0, 0.0_f64, 0);
    for name in &names {
        let (_, _, one) = film::pixels(&std::fs::read(a.join(name))?)?;
        let (_, _, two) = film::pixels(&std::fs::read(b.join(name))?)?;
        anyhow::ensure!(one.len() == two.len(), "{name}: sizes differ");
        let (share, step) = apart(&one, &two);
        if one == two {
            same += 1;
        } else {
            println!("{name}: {share:.3}% of pixels differ by over 10%, most {step}/255");
        }
        worst_share = worst_share.max(share);
        worst_step = worst_step.max(step);
    }
    println!(
        "{same} of {} stills identical; worst {worst_share:.3}% of pixels, {worst_step}/255",
        names.len()
    );
    Ok(())
}
