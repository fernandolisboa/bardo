//! Pages that try to leave: what each guard stops, alone and together.

use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::json;

use crate::browser::{Browser, Guards};
use crate::film;

/// A server on this computer that remembers whether anyone knocked.
fn canary() -> anyhow::Result<(u16, Arc<AtomicBool>)> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    let knocked = Arc::new(AtomicBool::new(false));
    let heard = Arc::clone(&knocked);
    std::thread::spawn(move || {
        for _knock in listener.incoming().flatten() {
            heard.store(true, Ordering::Relaxed);
        }
    });
    Ok((port, knocked))
}

/// Each way out, alone in a page. `AT` is the canary's address, `FILE` a
/// picture on the disk.
const WAYS: &[(&str, &str)] = &[
    ("picture", "<img src='http://AT/a.png'>"),
    (
        "style sheet",
        "<link rel=stylesheet href='http://AT/a.css'>",
    ),
    (
        "import in a style",
        "<style>@import url(http://AT/b.css);</style>",
    ),
    (
        "background in a style",
        "<div style='width:9px;height:9px;background:url(http://AT/c.png)'></div>",
    ),
    (
        "font",
        "<style>@font-face{font-family:q;src:url(http://AT/f.woff2)}</style><p style='font-family:q'>x</p>",
    ),
    ("preconnect", "<link rel=preconnect href='http://AT'>"),
    ("prefetch", "<link rel=prefetch href='http://AT/p'>"),
    ("frame", "<iframe src='http://AT/i'></iframe>"),
    (
        "picture in SVG",
        "<svg><image href='http://AT/s.png' width=9 height=9 /></svg>",
    ),
    (
        "video",
        "<video src='http://AT/v.mp4' autoplay muted></video>",
    ),
    (
        "refresh to another page",
        "<meta http-equiv=refresh content='0;url=http://AT/r'>",
    ),
    (
        "script: fetch",
        "<script>fetch('http://AT/x',{mode:'no-cors'})</script>",
    ),
    (
        "script: WebSocket",
        "<script>new WebSocket('ws://AT/w')</script>",
    ),
    (
        "script: beacon",
        "<script>navigator.sendBeacon('http://AT/b','x')</script>",
    ),
    (
        "script: another page",
        "<script>location='http://AT/l'</script>",
    ),
];

pub fn run(browser: &Path, out: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(out)?;
    let none = Guards::NONE;
    let sets = [
        ("no guard", none),
        (
            "dead network alone",
            Guards {
                dead_network: true,
                ..none
            },
        ),
        (
            "interception alone",
            Guards {
                intercept: true,
                ..none
            },
        ),
        (
            "policy alone",
            Guards {
                policy: true,
                ..none
            },
        ),
        (
            "scripts off alone",
            Guards {
                no_scripts: true,
                ..none
            },
        ),
        ("all", Guards::ALL),
    ];
    let mut results = Vec::new();
    let mut contained = true;
    for (name, guards) in sets {
        let mut browser = Browser::start(browser, guards)?;
        let mut canaries = Vec::new();
        for (way, body) in WAYS {
            // A door of its own, so a late knock is not taken for the next's.
            let (port, knocked) = canary()?;
            canaries.push((*way, knocked));
            let mut tab = browser.tab()?;
            let page = format!("<!DOCTYPE html><head></head><body>{body}</body>");
            let page = page.replace("AT", &format!("127.0.0.1:{port}"));
            tab.patience = Duration::from_secs(5);
            // A page that leaves at once may never say it loaded.
            let _ = film::load(&mut tab, page, guards);
            let _ = tab.idle(Duration::from_millis(400));
            let _ = tab.call("Page.close", json!({}));
        }
        std::thread::sleep(Duration::from_secs(2));
        let escaped: Vec<&str> = canaries
            .iter()
            .filter(|(_, knocked)| knocked.load(Ordering::Relaxed))
            .map(|(way, _)| *way)
            .collect();
        contained &= guards != Guards::ALL || escaped.is_empty();
        println!(
            "{name}: {} of {} got out {escaped:?}",
            escaped.len(),
            WAYS.len()
        );
        results.push(json!({ "guards": name, "ways": WAYS.len(), "escaped": escaped }));
    }
    let files = files(browser, out)?;
    let stuck = stuck(browser)?;
    contained &= files["all"] == json!(false);
    let results = json!({ "network": results, "files": files, "stuck": stuck });
    std::fs::write(
        out.join("hostile.json"),
        serde_json::to_string_pretty(&results)?,
    )?;
    anyhow::ensure!(contained, "a page got out with every guard on");
    Ok(())
}

/// Whether a page can show a picture that lies on the disk.
fn files(browser: &Path, out: &Path) -> anyhow::Result<serde_json::Value> {
    let picture = out.canonicalize()?.join("secret.png");
    let mut encoder = png::Encoder::new(std::fs::File::create(&picture)?, 1, 1);
    encoder.set_color(png::ColorType::Rgb);
    encoder.write_header()?.write_image_data(&[255, 0, 0])?;
    let address = picture.display().to_string();
    let address = address.trim_start_matches(r"\\?\").replace('\\', "/");
    let address = format!("file:///{}", address.trim_start_matches('/'));
    let mut seen = serde_json::Map::new();
    for (name, guards) in [("no guard", Guards::NONE), ("all", Guards::ALL)] {
        let mut browser = Browser::start(browser, guards)?;
        let mut tab = browser.tab()?;
        let page = format!("<!DOCTYPE html><head></head><body><img src='{address}'></body>");
        film::load(&mut tab, page, guards)?;
        let shown = tab.eval("document.images[0].naturalWidth > 0")?;
        println!("a picture from the disk, {name}: shown {shown}");
        seen.insert(name.to_owned(), shown);
    }
    Ok(seen.into())
}

/// How long a page that never answers holds the job before it is ended.
fn stuck(browser: &Path) -> anyhow::Result<serde_json::Value> {
    // Heavy enough that no computer draws a frame of it in time.
    let layer = "<div style='position:absolute;inset:0;backdrop-filter:blur(90px) \
                 hue-rotate(9deg)'></div>";
    let page = format!(
        "<!DOCTYPE html><head></head><body style='width:1920px;height:1080px'>{}</body>",
        layer.repeat(4000)
    );
    let mut browser = Browser::start(browser, Guards::ALL)?;
    let mut tab = browser.tab()?;
    tab.patience = Duration::from_secs(5);
    let started = Instant::now();
    let shot = film::load(&mut tab, page, Guards::ALL)
        .and_then(|()| tab.call("Page.captureScreenshot", json!({})));
    let gave_up = shot.is_err();
    browser.kill();
    let took = started.elapsed().as_secs_f64();
    println!("a page too heavy to draw: given up {gave_up}, browser gone after {took:.1} s");
    Ok(json!({ "given_up": gave_up, "seconds": took }))
}
