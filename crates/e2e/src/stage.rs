//! Source videos by the hour, which no journey could record: made as files
//! (`source-file`), or added as well, as the form does (`add-source`).

use std::path::{Path, PathBuf};

use anyhow::anyhow;
use bardo_app::Bardo;
use bardo_domain::CreditFound;
use serde_json::{Value, json};

use crate::seed::make;

/// A source video a journey needs, by the name of its file.
struct Kind {
    name: &'static str,
    seconds: u32,
    sound: bool,
    /// What the file is stretched to, in bytes, past what it plays.
    size: Option<u64>,
}

const KINDS: [Kind; 8] = [
    Kind::new("two-hours", 2 * 60 * 60),
    Kind::new("five-hours", 5 * 60 * 60),
    Kind::new("half-an-hour", 30 * 60),
    Kind::new("ten-minutes", 10 * 60),
    Kind::new("half-a-minute", 30),
    Kind {
        sound: false,
        ..Kind::new("no-sound", 3 * 60)
    },
    Kind {
        size: Some(3 << 30),
        ..Kind::new("several-gigabytes", 5 * 60)
    },
    // Text with a video's name.
    Kind::new("not-a-video", 0),
];

impl Kind {
    const fn new(name: &'static str, seconds: u32) -> Self {
        Self {
            name,
            seconds,
            sound: true,
            size: None,
        }
    }
}

/// Where the showcase keeps its source videos, outside the projects.
fn folder() -> anyhow::Result<PathBuf> {
    Ok(bardo_storage::default_projects_dir()?
        .parent()
        .ok_or_else(|| anyhow!("the projects folder's parent"))?
        .join("Source videos"))
}

/// Makes the source video `name`, at a frame a second: long to Bardo, quick
/// to make.
pub fn source_file(name: &str) -> anyhow::Result<PathBuf> {
    let kind = KINDS
        .iter()
        .find(|kind| kind.name == name)
        .ok_or_else(|| anyhow!("no source video is called {name}"))?;
    let folder = folder()?;
    std::fs::create_dir_all(&folder)?;
    let file = folder.join(format!("{name}.mp4"));
    if kind.seconds == 0 {
        std::fs::write(&file, "Not a video: notes with a video's name.\n")?;
        return Ok(file);
    }
    let ffmpeg = bardo_media::ffmpeg::Ffmpeg::locate()
        .map_err(|error| anyhow!("the bundled ffmpeg: {error:?}"))?
        .ffmpeg_path()
        .to_path_buf();
    let picture = format!("testsrc2=s=320x180:r=1:d={}", kind.seconds);
    let sound = format!("sine=f=220:r=16000:d={}", kind.seconds);
    let mut args = vec!["-f", "lavfi", "-i", &picture];
    if kind.sound {
        args.extend(["-f", "lavfi", "-i", &sound, "-c:a", "aac", "-b:a", "16k"]);
    }
    args.extend(["-pix_fmt", "yuv420p", "-c:v", "mpeg4"]);
    make(&ffmpeg, &args, &file)?;
    if let Some(size) = kind.size {
        grow(&file, size)?;
    }
    Ok(file)
}

/// Stretches an MP4 to `size` with one empty `free` box, which players skip.
fn grow(file: &Path, size: u64) -> anyhow::Result<()> {
    use std::io::{Seek as _, SeekFrom, Write as _};
    let mut open = std::fs::OpenOptions::new().write(true).open(file)?;
    let end = open.seek(SeekFrom::End(0))?;
    let rest = size
        .checked_sub(end)
        .ok_or_else(|| anyhow!("{} is larger already", file.display()))?;
    // A size of 1 says that the real one follows the box's name.
    open.write_all(&1u32.to_be_bytes())?;
    open.write_all(b"free")?;
    open.write_all(&rest.to_be_bytes())?;
    open.set_len(size)?;
    Ok(())
}

/// Adds the source video `name`, as the form does, to the channel `channel`
/// (none under *No project*), with `link` as if its network had not
/// answered and `author` typed.
pub fn add_source(
    bardo: &mut Bardo,
    name: &str,
    [channel, link, author]: [&str; 3],
) -> anyhow::Result<Value> {
    let file = source_file(name)?;
    let mut form = bardo.new_source_video();
    form.channel = match channel {
        "" => None,
        channel => Some(
            bardo
                .source_channels()?
                .into_iter()
                .find(|(_, name)| name == channel)
                .ok_or_else(|| anyhow!("no channel is called {channel}"))?
                .0,
        ),
    };
    form.set_file(
        bardo
            .source_worker()
            .inspect(&file)
            .map_err(|error| anyhow!("{name}: {error}"))?,
    );
    if let Some(link) = form.set_link(link) {
        form.answered(
            &link,
            &CreditFound {
                author: (!author.is_empty()).then(|| author.to_owned()),
                ..CreditFound::default()
            },
        );
    }
    bardo
        .save_source_video(&form)
        .map_err(|error| anyhow!("{name}: {error}"))?;
    Ok(json!({ "file": file }))
}

#[cfg(test)]
mod tests {
    use bardo_storage::Database;

    use super::*;

    #[test]
    fn a_video_is_stretched_by_one_box() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("video.mp4");
        std::fs::write(&file, b"begins").unwrap();
        grow(&file, 100).unwrap();
        let held = std::fs::read(&file).unwrap();
        assert_eq!(held.len(), 100);
        assert_eq!(&held[..14], b"begins\0\0\0\x01free");
        assert_eq!(held[14..22], 94u64.to_be_bytes());
        assert!(grow(&file, 10).is_err());
    }
}
