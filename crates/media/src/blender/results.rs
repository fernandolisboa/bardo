//! Reading what a run left. All of it is hostile, and the run may still be
//! alive: each result is opened once, following no link in any part of the
//! path under the run's folder, checked on that open file, and read from it
//! alone. The original is never moved, opened again or given to ffmpeg.

use std::io::{Read as _, Write as _};
use std::path::Path;

use cap_fs_ext::{DirExt as _, FollowSymlinks, OpenOptionsFollowExt as _};
use cap_std::ambient_authority;
use cap_std::fs::{Dir, File, OpenOptions};
use image::{DynamicImage, ImageDecoder as _, RgbImage};

/// Why a result is not taken.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    #[error("{0} is not there")]
    Missing(String),
    #[error("{0} is a link, a folder or something else than a file")]
    NotAFile(String),
    #[error("{0} is too large")]
    TooLarge(String),
    #[error("{0} changed while it was read")]
    Changed(String),
    #[error("a frame is not a picture: {0}")]
    NotAPicture(String),
    #[error("a frame is {0} x {1}, not the size asked for")]
    OtherSize(u32, u32),
}

/// A run's folder, opened before the run: nothing in it leads out.
pub(super) fn folder(path: &Path) -> std::io::Result<Dir> {
    Dir::open_ambient_dir(path, ambient_authority())
}

fn open(room: &Dir, name: &str, most: u64) -> Result<(File, u64), Refused> {
    let refused = |error: std::io::Error| match error.kind() {
        std::io::ErrorKind::NotFound => Refused::Missing(name.to_owned()),
        _ => Refused::NotAFile(name.to_owned()),
    };
    let out = room.open_dir_nofollow("out").map_err(refused)?;
    let mut how = OpenOptions::new();
    how.read(true).follow(FollowSymlinks::No);
    #[cfg(unix)]
    {
        // A pipe would keep Bardo waiting for someone to write to it.
        use cap_std::fs::OpenOptionsExt as _;
        how.custom_flags(0o4000);
    }
    let file = out.open_with(name, &how).map_err(refused)?;
    let held = file.metadata().map_err(refused)?;
    if !held.is_file() {
        return Err(Refused::NotAFile(name.to_owned()));
    }
    if held.len() > most {
        return Err(Refused::TooLarge(name.to_owned()));
    }
    Ok((file, held.len()))
}

/// The bytes of `out/<name>`, at most `most` of them.
pub(super) fn read(room: &Dir, name: &str, most: u64) -> Result<Vec<u8>, Refused> {
    let (file, length) = open(room, name, most)?;
    let mut bytes = Vec::new();
    let read = (&file).take(most + 1).read_to_end(&mut bytes);
    let now = file.metadata().map(|now| now.len());
    if read.is_err() || bytes.len() as u64 != length || now.ok() != Some(length) {
        return Err(Refused::Changed(name.to_owned()));
    }
    Ok(bytes)
}

/// Copies `out/<name>` to `to`, a file of Bardo's that is not there yet.
pub(super) fn copy(room: &Dir, name: &str, most: u64, to: &Path) -> Result<(), Refused> {
    let (file, length) = open(room, name, most)?;
    let changed = |_| Refused::Changed(name.to_owned());
    let mut copy = std::fs::File::create_new(to).map_err(changed)?;
    let written = std::io::copy(&mut (&file).take(most + 1), &mut copy).map_err(changed)?;
    copy.flush().map_err(changed)?;
    if written != length {
        return Err(Refused::Changed(name.to_owned()));
    }
    Ok(())
}

/// Removes a frame Bardo has its own copy of, so that a long clip does not
/// fill the run's room. One that cannot be removed goes with the room.
pub(super) fn done_with(room: &Dir, name: &str) {
    if let Ok(out) = room.open_dir_nofollow("out") {
        let _ = out.remove_file(name);
    }
}

/// The most a frame's file may hold: its pixels as they are, and some.
pub(super) fn most_of(size: (u32, u32)) -> u64 {
    u64::from(size.0) * u64::from(size.1) * 3 + 1024 * 1024
}

type Png<'a> = image::codecs::png::PngDecoder<std::io::Cursor<&'a [u8]>>;

/// What is not a pixel (a profile, a text) can unfold to gigabytes: past
/// what a picture of `size` takes it is left out, or the file is refused.
fn png(bytes: &[u8], size: (u32, u32)) -> image::ImageResult<Png<'_>> {
    let mut limits = image::Limits::no_limits();
    limits.max_alloc = Some(most_of(size) * 2);
    Png::with_limits(std::io::Cursor::new(bytes), limits)
}

/// Decodes a frame, which must be a PNG of `size` in 8-bit RGB: its header
/// is looked at before a pixel is.
pub(super) fn picture(bytes: &[u8], size: (u32, u32)) -> Result<RgbImage, Refused> {
    let not = |error: image::ImageError| Refused::NotAPicture(error.to_string());
    let png = png(bytes, size).map_err(not)?;
    let (width, height) = png.dimensions();
    if (width, height) != size {
        return Err(Refused::OtherSize(width, height));
    }
    if png.color_type() != image::ColorType::Rgb8 {
        return Err(Refused::NotAPicture("not 8-bit RGB".to_owned()));
    }
    Ok(DynamicImage::from_decoder(png).map_err(not)?.into_rgb8())
}

/// How far apart two pictures of one size are: the mean difference of their
/// channels, and the share of pixels with a channel off by over 40 of 255.
pub(super) fn apart(one: &RgbImage, other: &RgbImage) -> (f64, f64) {
    let pixels = f64::from(one.width()) * f64::from(one.height());
    let (mut sum, mut off) = (0u64, 0u64);
    for (a, b) in one.pixels().zip(other.pixels()) {
        let each = [0, 1, 2].map(|channel| a.0[channel].abs_diff(b.0[channel]));
        sum += each.iter().map(|by| u64::from(*by)).sum::<u64>();
        off += u64::from(each.iter().any(|by| *by > 40));
    }
    (sum as f64 / (pixels * 3.0), off as f64 / pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        RgbImage::from_pixel(width, height, image::Rgb([9, 9, 9]))
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        bytes.into_inner()
    }

    /// A kilobyte in the file that unfolds to far more than the picture.
    #[test]
    fn what_unfolds_beside_the_pixels_is_not_held() {
        use image::ImageEncoder as _;
        let with = |profile: usize| {
            let mut bytes = Vec::new();
            let mut encoder = image::codecs::png::PngEncoder::new(&mut bytes);
            encoder.set_icc_profile(vec![0; profile]).unwrap();
            encoder
                .write_image(&[9; 96], 8, 4, image::ExtendedColorType::Rgb8)
                .unwrap();
            bytes
        };
        let held = |bytes: &[u8]| {
            let mut png = super::png(bytes, (8, 4)).unwrap();
            png.icc_profile().unwrap().map(|profile| profile.len())
        };
        assert_eq!(held(&with(100)), Some(100));
        let large = with(64 << 20);
        assert!(large.len() < 1 << 20);
        assert_eq!(held(&large), None);
        assert!(picture(&large, (8, 4)).is_ok());
    }

    struct Yard {
        _home: tempfile::TempDir,
        root: std::path::PathBuf,
        room: Dir,
    }

    fn yard() -> Yard {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().to_owned();
        std::fs::create_dir_all(root.join("room/out")).unwrap();
        std::fs::write(root.join("secret.png"), png(8, 4)).unwrap();
        let room = folder(&root.join("room")).unwrap();
        Yard {
            _home: home,
            root,
            room,
        }
    }

    #[test]
    fn a_plain_file_is_read_and_taken_away() {
        let yard = yard();
        std::fs::write(yard.root.join("room/out/0001.png"), png(8, 4)).unwrap();
        let bytes = read(&yard.room, "0001.png", 10_000).unwrap();
        assert_eq!(picture(&bytes, (8, 4)).unwrap().dimensions(), (8, 4));
        done_with(&yard.room, "0001.png");
        assert_eq!(
            read(&yard.room, "0001.png", 10_000),
            Err(Refused::Missing("0001.png".to_owned()))
        );
    }

    #[test]
    fn a_folder_or_a_file_too_large_is_refused() {
        let yard = yard();
        std::fs::create_dir(yard.root.join("room/out/0001.png")).unwrap();
        assert!(matches!(
            read(&yard.room, "0001.png", 10_000),
            Err(Refused::NotAFile(_))
        ));
        std::fs::write(yard.root.join("room/out/0002.png"), vec![0; 101]).unwrap();
        assert_eq!(
            read(&yard.room, "0002.png", 100),
            Err(Refused::TooLarge("0002.png".to_owned()))
        );
        let to = yard.root.join("copy.blend");
        assert!(copy(&yard.room, "0002.png", 100, &to).is_err());
        assert!(!to.exists());
        copy(&yard.room, "0002.png", 101, &to).unwrap();
        assert_eq!(std::fs::metadata(&to).unwrap().len(), 101);
    }

    #[test]
    fn another_size_or_no_picture_is_refused() {
        assert_eq!(picture(&png(8, 5), (8, 4)), Err(Refused::OtherSize(8, 5)));
        assert!(matches!(
            picture(b"not a picture", (8, 4)),
            Err(Refused::NotAPicture(_))
        ));
        let mut clear = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(8, 4)
            .write_to(&mut clear, image::ImageFormat::Png)
            .unwrap();
        assert!(matches!(
            picture(clear.get_ref(), (8, 4)),
            Err(Refused::NotAPicture(_))
        ));
        let mut cut = png(8, 4);
        cut.truncate(cut.len() - 20);
        assert!(picture(&cut, (8, 4)).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_refused_in_every_part_of_the_path() {
        use std::os::unix::fs::symlink;
        let yard = yard();
        let out = yard.root.join("room/out");
        symlink(yard.root.join("secret.png"), out.join("0001.png")).unwrap();
        assert!(matches!(
            read(&yard.room, "0001.png", 10_000),
            Err(Refused::NotAFile(_))
        ));
        std::fs::write(yard.root.join("room/inside.png"), png(8, 4)).unwrap();
        symlink("../inside.png", out.join("0002.png")).unwrap();
        assert!(read(&yard.room, "0002.png", 10_000).is_err());
        std::fs::remove_dir_all(&out).unwrap();
        symlink(&yard.root, &out).unwrap();
        assert!(read(&yard.room, "secret.png", 10_000).is_err());
        done_with(&yard.room, "secret.png");
        assert!(yard.root.join("secret.png").exists());
    }

    /// A junction needs no right a script lacks, unlike a symbolic link.
    #[cfg(windows)]
    #[test]
    fn a_junction_is_refused_in_every_part_of_the_path() {
        let junction = |at: &Path, to: &Path| {
            let made = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .arg(at)
                .arg(to)
                .output()
                .unwrap();
            assert!(made.status.success(), "{made:?}");
        };
        let yard = yard();
        let out = yard.root.join("room").join("out");
        junction(&out.join("0001.png"), &yard.root);
        assert!(matches!(
            read(&yard.room, "0001.png", 10_000),
            Err(Refused::NotAFile(_))
        ));
        std::fs::remove_dir_all(&out).unwrap();
        junction(&out, &yard.root);
        assert!(read(&yard.room, "secret.png", 10_000).is_err());
        done_with(&yard.room, "secret.png");
        assert!(yard.root.join("secret.png").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_pipe_does_not_keep_bardo_waiting() {
        let yard = yard();
        let made = std::process::Command::new("mkfifo")
            .arg(yard.root.join("room/out/0001.png"))
            .status()
            .unwrap();
        assert!(made.success());
        assert!(matches!(
            read(&yard.room, "0001.png", 10_000),
            Err(Refused::NotAFile(_))
        ));
    }

    /// A result swapped for another while it is read: the file that was
    /// opened is the one read, whatever its name leads to by then.
    #[test]
    fn a_file_swapped_after_it_was_opened_is_not_the_one_read() {
        let yard = yard();
        let at = yard.root.join("room/out/0001.png");
        std::fs::write(&at, vec![1; 50]).unwrap();
        let (file, length) = open(&yard.room, "0001.png", 1000).unwrap();
        // Windows refuses it while the file is open; elsewhere it is done.
        if std::fs::rename(yard.root.join("secret.png"), &at).is_err() {
            std::fs::write(&at, vec![1; 60]).unwrap();
        }
        let mut bytes = Vec::new();
        (&file).read_to_end(&mut bytes).unwrap();
        assert!(bytes.iter().all(|byte| *byte == 1));
        assert!(length == 50);
    }

    #[test]
    fn pictures_are_told_apart() {
        let one = RgbImage::from_pixel(10, 10, image::Rgb([10, 10, 10]));
        let mut other = one.clone();
        assert_eq!(apart(&one, &other), (0.0, 0.0));
        other.put_pixel(0, 0, image::Rgb([10, 10, 70]));
        assert_eq!(apart(&one, &other), (0.2, 0.01));
    }
}
