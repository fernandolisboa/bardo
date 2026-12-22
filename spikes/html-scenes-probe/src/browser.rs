//! Finding, starting and stopping a Chromium-based browser without a window.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use anyhow::Context;
use serde_json::json;

use crate::cdp::Connection;

/// Where each browser installs itself, as (name, environment variable of
/// the folder it is under, path below it).
#[cfg(windows)]
const PLACES: &[(&str, &str, &str)] = &[
    (
        "Edge",
        "ProgramFiles(x86)",
        r"Microsoft\Edge\Application\msedge.exe",
    ),
    (
        "Edge",
        "ProgramFiles",
        r"Microsoft\Edge\Application\msedge.exe",
    ),
    (
        "Chrome",
        "ProgramFiles",
        r"Google\Chrome\Application\chrome.exe",
    ),
    (
        "Chrome",
        "LOCALAPPDATA",
        r"Google\Chrome\Application\chrome.exe",
    ),
    (
        "Brave",
        "ProgramFiles",
        r"BraveSoftware\Brave-Browser\Application\brave.exe",
    ),
    (
        "Brave",
        "LOCALAPPDATA",
        r"BraveSoftware\Brave-Browser\Application\brave.exe",
    ),
    (
        "Vivaldi",
        "LOCALAPPDATA",
        r"Vivaldi\Application\vivaldi.exe",
    ),
    (
        "Vivaldi",
        "ProgramFiles",
        r"Vivaldi\Application\vivaldi.exe",
    ),
    ("Opera", "LOCALAPPDATA", r"Programs\Opera\opera.exe"),
    ("Opera", "ProgramFiles", r"Opera\opera.exe"),
    (
        "Helium",
        "LOCALAPPDATA",
        r"imput\Helium\Application\chrome.exe",
    ),
    (
        "Chromium",
        "LOCALAPPDATA",
        r"Chromium\Application\chrome.exe",
    ),
];

/// The browsers installed in their usual places.
#[cfg(windows)]
pub fn find() -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    for (name, folder, below) in PLACES {
        let Some(folder) = std::env::var_os(folder) else {
            continue;
        };
        let path = Path::new(&folder).join(below);
        if path.is_file() && !found.iter().any(|(n, _)| n == name) {
            found.push(((*name).to_owned(), path));
        }
    }
    found
}

#[cfg(not(windows))]
pub fn find() -> Vec<(String, PathBuf)> {
    [
        ("Chrome", "/usr/bin/google-chrome"),
        ("Edge", "/usr/bin/microsoft-edge"),
        ("Chromium", "/usr/bin/chromium"),
    ]
    .into_iter()
    .map(|(name, path)| (name.to_owned(), PathBuf::from(path)))
    .filter(|(_, path)| path.is_file())
    .collect()
}

/// What keeps a page to itself, each measured alone and together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Guards {
    /// The browser itself is started with nowhere to connect to.
    pub dead_network: bool,
    /// Every request is stopped at the DevTools connection.
    pub intercept: bool,
    /// The page is served with a content security policy that allows nothing.
    pub policy: bool,
    /// The page's scripts do not run.
    pub no_scripts: bool,
}

impl Guards {
    pub const ALL: Self = Self {
        dead_network: true,
        intercept: true,
        policy: true,
        no_scripts: true,
    };
    pub const NONE: Self = Self {
        dead_network: false,
        intercept: false,
        policy: false,
        no_scripts: false,
    };
}

pub struct Browser {
    child: Child,
    profile: PathBuf,
    port: u16,
    root: Connection,
    pub version: String,
    pub started_in: Duration,
}

impl Browser {
    /// Starts `path` with a profile of its own, empty and thrown away after,
    /// so the user's browser, sign-ins and extensions are never touched.
    pub fn start(path: &Path, guards: Guards) -> anyhow::Result<Self> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let profile = std::env::temp_dir().join(format!(
            "bardo-html-scene-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        // One left by a run that was killed would name a port long closed.
        let _ = std::fs::remove_dir_all(&profile);
        std::fs::create_dir(&profile)?;
        let started = Instant::now();
        let mut command = Command::new(path);
        command
            .arg(format!("--user-data-dir={}", profile.display()))
            .args([
                "--headless=new",
                "--remote-debugging-port=0",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-extensions",
                "--disable-sync",
                "--disable-background-networking",
                "--disable-component-update",
                "--disable-default-apps",
                "--mute-audio",
                "--hide-scrollbars",
                // The same pixels on every computer: drawn by the processor,
                // in sRGB, letters neither hinted nor coloured at the edges.
                "--disable-gpu",
                "--force-color-profile=srgb",
                "--force-device-scale-factor=1",
                "--font-render-hinting=none",
                "--disable-lcd-text",
                // A frame depends on its time alone, not on the frame before:
                // no layer moved by the compositor's own clock, no tile
                // repainted only in part.
                "--disable-threaded-animation",
                "--disable-partial-raster",
                // Tabs side by side are all drawn, none is put to sleep.
                "--disable-renderer-backgrounding",
                "--disable-backgrounding-occluded-windows",
            ]);
        if guards.dead_network {
            command.args([
                "--host-resolver-rules=MAP * ~NOTFOUND",
                // Port 9 of this computer, the loopback address included.
                "--proxy-server=http://127.0.0.1:9",
                "--proxy-bypass-list=<-loopback>",
            ]);
        }
        let mut child = command
            .arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("starting {}", path.display()))?;
        let opened = (|| {
            let (port, endpoint) = wait_for_port(&mut child, &profile)?;
            let mut root = Connection::open(port, &endpoint)?;
            let version = root.call("Browser.getVersion", json!({}))?["product"]
                .as_str()
                .unwrap_or("unknown")
                .to_owned();
            anyhow::Ok((port, root, version))
        })();
        let (port, root, version) = match opened {
            Ok(opened) => opened,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_dir_all(&profile);
                return Err(error);
            }
        };
        Ok(Self {
            child,
            profile,
            port,
            root,
            version,
            started_in: started.elapsed(),
        })
    }

    /// A new tab in a window of its own, so none is behind another, with a connection of its own so tabs can be driven from
    /// several threads.
    pub fn tab(&mut self) -> anyhow::Result<Connection> {
        let made = self.root.call(
            "Target.createTarget",
            json!({ "url": "about:blank", "newWindow": true }),
        )?;
        let id = made["targetId"].as_str().context("a tab without an id")?;
        Connection::open(self.port, &format!("/devtools/page/{id}"))
    }

    /// Ends the browser at once, as a stuck page needs.
    pub fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.root.call("Browser.close", json!({}));
        let asked = Instant::now();
        while asked.elapsed() < Duration::from_secs(5) {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        self.kill();
        // Windows frees the profile's files a moment after the process ends.
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.profile).is_ok() || !self.profile.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// The browser writes the port it picked, and its address, in its profile.
fn wait_for_port(child: &mut Child, profile: &Path) -> anyhow::Result<(u16, String)> {
    let file = profile.join("DevToolsActivePort");
    let asked = Instant::now();
    while asked.elapsed() < Duration::from_secs(60) {
        if let Ok(text) = std::fs::read_to_string(&file) {
            let mut lines = text.lines();
            if let (Some(Ok(port)), Some(endpoint)) = (lines.next().map(str::parse), lines.next()) {
                return Ok((port, endpoint.to_owned()));
            }
        }
        if let Some(status) = child.try_wait()? {
            anyhow::bail!("the browser ended before it could be driven: {status}");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    anyhow::bail!("the browser never opened its DevTools port")
}
