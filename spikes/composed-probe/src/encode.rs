//! Frames to ffmpeg, PNG writing, and the encoder the sidecar offers.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// RGBA bytes as a PNG.
pub fn png(width: u32, height: u32, rgba: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(rgba)?;
    }
    Ok(out)
}

/// The H.264 encoder Bardo's LGPL sidecar has (OpenH264), else what this
/// ffmpeg has, so the spike also runs on a system ffmpeg.
pub fn encoder(ffmpeg: &Path) -> anyhow::Result<String> {
    let out = Command::new(ffmpeg)
        .args(["-hide_banner", "-encoders"])
        .output()?;
    let list = String::from_utf8_lossy(&out.stdout);
    let has = |name: &str| {
        list.lines()
            .any(|l| l.split_whitespace().nth(1) == Some(name))
    };
    Ok(["libopenh264", "libx264", "mpeg4"]
        .into_iter()
        .find(|e| has(e))
        .unwrap_or("mpeg4")
        .to_string())
}

pub fn encode_args(encoder: &str) -> Vec<String> {
    let mut args: Vec<String> = vec!["-c:v".into(), encoder.into()];
    match encoder {
        "libopenh264" => args.extend(["-b:v".into(), "8M".into()]),
        "libx264" => args.extend([
            "-preset".into(),
            "veryfast".into(),
            "-crf".into(),
            "18".into(),
        ]),
        _ => args.extend(["-q:v".into(), "3".into()]),
    }
    args.extend(["-pix_fmt".into(), "yuv420p".into()]);
    args
}

/// An ffmpeg that reads raw RGBA frames on stdin and writes `out` (or
/// nothing, with `out` None, to time the drawing and piping alone).
pub struct Pipe {
    child: std::process::Child,
}

impl Pipe {
    pub fn start(
        ffmpeg: &Path,
        (w, h): (u32, u32),
        fps: u32,
        encoder: &str,
        out: Option<&Path>,
    ) -> anyhow::Result<Self> {
        let mut cmd = Command::new(ffmpeg);
        cmd.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
        ])
        .args([
            "-s",
            &format!("{w}x{h}"),
            "-r",
            &fps.to_string(),
            "-i",
            "pipe:0",
        ]);
        match out {
            Some(out) => {
                cmd.args(encode_args(encoder)).arg(out);
            }
            None => {
                cmd.args(["-f", "null", "-"]);
            }
        }
        let child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()?;
        Ok(Self { child })
    }

    pub fn write(&mut self, frame: &[u8]) -> anyhow::Result<()> {
        self.child
            .stdin
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("ffmpeg's stdin is closed"))?
            .write_all(frame)?;
        Ok(())
    }

    pub fn finish(mut self) -> anyhow::Result<()> {
        drop(self.child.stdin.take());
        let status = self.child.wait()?;
        anyhow::ensure!(status.success(), "ffmpeg failed: {status}");
        Ok(())
    }
}

pub fn run(cmd: &mut Command) -> anyhow::Result<()> {
    let out = cmd.output()?;
    anyhow::ensure!(
        out.status.success(),
        "ffmpeg failed: {}\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(())
}
