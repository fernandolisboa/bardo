//! The two clips ffmpeg draws by itself (the zoom or pan Bardo has today,
//! and the same with `displace`), and the encoder the mesh's frames are
//! piped into. Every clip is encoded as Bardo's software path encodes
//! (`libopenh264`, crates/media/src/ffmpeg/encoders.rs).

use std::io::Write;
use std::path::Path;
use std::process::{Child, Command, Stdio};

use anyhow::{Context, Result, bail};
use bardo_domain::Motion;

/// Bardo's `zoompan` for `motion` over `frames` frames (render.rs), with
/// `hold` frames out per frame in.
pub fn zoompan(motion: Motion, frames: u32, hold: u32, size: (u32, u32), fps: u32) -> String {
    let (from, to) = motion.views();
    let span = frames.saturating_sub(1).max(1);
    let progress = format!("clip(on/{span},0,1)");
    let ratio = to.zoom / from.zoom;
    let zoom = format!("{:.6}*pow({ratio:.6},{progress})", from.zoom);
    let place = |a: f64, b: f64| format!("{a:.6}+{:.6}*{progress}", b - a);
    format!(
        "zoompan=z='{zoom}':x='(iw-iw/zoom)*({})':y='(ih-ih/zoom)*({})':d={hold}:\
         s={}x{}:fps={fps}",
        place(from.x, to.x),
        place(from.y, to.y),
        size.0,
        size.1,
    )
}

fn encoder_args() -> Vec<String> {
    [
        "-c:v",
        "libopenh264",
        "-profile:v",
        "high",
        "-allow_skip_frames",
        "0",
        "-b:v",
        "12000000",
        "-maxrate",
        "18000000",
        "-bufsize",
        "24000000",
        "-g",
        "60",
        "-pix_fmt",
        "yuv420p",
    ]
    .map(str::to_owned)
    .to_vec()
}

fn run(mut command: Command) -> Result<()> {
    let output = command
        .stdin(Stdio::null())
        .output()
        .context("starting ffmpeg")?;
    if !output.status.success() {
        bail!(
            "ffmpeg failed: {}",
            String::from_utf8_lossy(&output.stderr)
                .lines()
                .rev()
                .take(12)
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
    Ok(())
}

fn base(ffmpeg: &Path, threads: Option<u32>) -> Command {
    let mut command = Command::new(ffmpeg);
    command.args(["-hide_banner", "-nostats", "-loglevel", "error", "-y"]);
    if let Some(n) = threads {
        command.args(["-filter_threads", &n.to_string()]);
    }
    command
}

/// Bardo's framing of a still at `width` × `height` (render.rs,
/// `Framing::Crop { x: 0.5, y: 0.5 }`).
fn framing(width: u32, height: u32) -> String {
    format!(
        "crop=w='min(iw,ih*{width}/{height})':h='min(ih,iw*{height}/{width})':\
         x='(iw-ow)*0.5':y='(ih-oh)*0.5',scale={width}:{height}:flags=bicubic"
    )
}

/// The motion Bardo has today: the still framed at twice the output's
/// size once, then `zoompan`.
pub fn zoom_still(
    ffmpeg: &Path,
    still: &Path,
    motion: Motion,
    frames: u32,
    size: (u32, u32),
    fps: u32,
    out: &Path,
) -> Result<()> {
    let mut command = base(ffmpeg, None);
    command.arg("-i").arg(still).args([
        "-vf",
        &format!(
            "{},setsar=1,format=yuv444p,{},setsar=1,format=yuv420p",
            framing(size.0 * 2, size.1 * 2),
            zoompan(motion, frames, frames, size, fps)
        ),
        "-frames:v",
        &frames.to_string(),
    ]);
    command.args(encoder_args()).arg(out);
    run(command)
}

/// The same motion with `displace`: the large picture moved by the maps
/// (faded in from no offset to their full strength over the clip with
/// `xfade`), then the same `zoompan` one frame out per frame in.
pub fn displace(
    ffmpeg: &Path,
    still: &Path,
    maps: [&Path; 3],
    motion: Motion,
    frames: u32,
    size: (u32, u32),
    fps: u32,
    out: &Path,
) -> Result<()> {
    let [xmap, ymap, neutral] = maps;
    let held = format!(
        "loop=loop={}:size=1:start=0,setpts=N/({fps}*TB)",
        frames - 1
    );
    let duration = f64::from(frames - 1) / f64::from(fps);
    let fade = format!("xfade=transition=fade:duration={duration:.6}:offset=0");
    let graph = format!(
        "[0:v]{},setsar=1,format=yuv444p,{held}[src];\
         [1:v]format=gray,{held}[x];\
         [2:v]format=gray,{held}[y];\
         [3:v]format=gray,{held},split=2[n1][n2];\
         [n1][x]{fade}[xf];[n2][y]{fade}[yf];\
         [xf]split=3[x1][x2][x3];[x1][x2][x3]mergeplanes=0x001020:yuv444p[xm];\
         [yf]split=3[y1][y2][y3];[y1][y2][y3]mergeplanes=0x001020:yuv444p[ym];\
         [src][xm][ym]displace=edge=smear,{},setsar=1,format=yuv420p[v]",
        framing(size.0 * 2, size.1 * 2),
        zoompan(motion, frames, 1, size, fps)
    );
    let mut command = base(ffmpeg, None);
    for input in [still, xmap, ymap, neutral] {
        command
            .args(["-framerate", &fps.to_string(), "-i"])
            .arg(input);
    }
    command.args([
        "-filter_complex",
        &graph,
        "-map",
        "[v]",
        "-frames:v",
        &frames.to_string(),
    ]);
    command.args(encoder_args()).arg(out);
    run(command)
}

/// An encoder reading raw RGBA frames of `size` from its input.
pub struct Encoder {
    child: Child,
}

impl Encoder {
    pub fn start(ffmpeg: &Path, size: (u32, u32), fps: u32, out: &Path) -> Result<Encoder> {
        let mut command = base(ffmpeg, None);
        command.args([
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            &format!("{}x{}", size.0, size.1),
            "-framerate",
            &fps.to_string(),
            "-i",
            "-",
            "-vf",
            "setsar=1",
        ]);
        command.args(encoder_args()).arg(out);
        let child = command
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("starting ffmpeg")?;
        Ok(Encoder { child })
    }

    pub fn frame(&mut self, rgba: &[u8]) -> Result<()> {
        self.child
            .stdin
            .as_mut()
            .context("ffmpeg's input")?
            .write_all(rgba)
            .context("writing a frame to ffmpeg")
    }

    pub fn finish(mut self) -> Result<()> {
        drop(self.child.stdin.take());
        let output = self.child.wait_with_output()?;
        if !output.status.success() {
            bail!("ffmpeg failed: {}", String::from_utf8_lossy(&output.stderr));
        }
        Ok(())
    }
}
