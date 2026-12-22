//! What identifies a very large video file (#705): its size and samples of
//! what it holds, read in a moment whatever the size.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use sha2::{Digest, Sha256};

/// How many samples are read, from the first bytes to the last, evenly
/// spread.
const SAMPLES: u64 = 64;
const SAMPLE_BYTES: u64 = 64 * 1024;

/// A file's size and what identifies it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fingerprint {
    /// In bytes.
    pub size: u64,
    pub code: String,
}

/// Reads the fingerprint of the file at `path`: SHA-256 over its size and
/// 4 MB of samples, or the whole of a smaller file. The file is only read.
pub fn fingerprint(path: &Path) -> io::Result<Fingerprint> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let mut hasher = Sha256::new();
    hasher.update(size.to_le_bytes());
    if size <= SAMPLES * SAMPLE_BYTES {
        io::copy(&mut file, &mut hasher)?;
    } else {
        let mut sample = vec![0; SAMPLE_BYTES as usize];
        let last = u128::from(size - SAMPLE_BYTES);
        for at in 0..SAMPLES {
            // 128 bits: a file's size times the count may not fit in 64.
            let start = last * u128::from(at) / u128::from(SAMPLES - 1);
            file.seek(SeekFrom::Start(u64::try_from(start).unwrap_or(u64::MAX)))?;
            file.read_exact(&mut sample)?;
            hasher.update(&sample);
        }
    }
    let code = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(Fingerprint { size, code })
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    const LARGE: u64 = 3 * SAMPLES * SAMPLE_BYTES;

    /// A sparse file of `size` bytes with `marks` written in it.
    fn file(folder: &tempfile::TempDir, name: &str, size: u64, marks: &[u64]) -> String {
        let path = folder.path().join(name);
        let mut file = File::create(&path).unwrap();
        file.set_len(size).unwrap();
        for at in marks {
            file.seek(SeekFrom::Start(*at)).unwrap();
            file.write_all(b"x").unwrap();
        }
        drop(file);
        let read = fingerprint(&path).unwrap();
        assert_eq!(read.size, size);
        read.code
    }

    #[test]
    fn the_same_content_has_the_same_fingerprint_wherever_it_is() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(
            file(&folder, "a.mp4", LARGE, &[0, LARGE - 1]),
            file(&folder, "moved.mp4", LARGE, &[0, LARGE - 1])
        );
    }

    #[test]
    fn another_size_start_or_end_is_another_file() {
        let folder = tempfile::tempdir().unwrap();
        let first = file(&folder, "a", LARGE, &[]);
        assert_ne!(first, file(&folder, "b", LARGE + 1, &[]));
        assert_ne!(first, file(&folder, "c", LARGE, &[0]));
        assert_ne!(first, file(&folder, "d", LARGE, &[LARGE - 1]));
    }

    #[test]
    fn a_small_file_is_read_whole() {
        let folder = tempfile::tempdir().unwrap();
        assert_ne!(
            file(&folder, "a", 100_000, &[70_000]),
            file(&folder, "b", 100_000, &[70_001])
        );
        assert_ne!(file(&folder, "c", 0, &[]), "");
    }

    #[test]
    fn twenty_gigabytes_are_known_in_a_moment() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("long.mp4");
        // Sparse where the file system allows it; Windows would write it
        // all out.
        if cfg!(windows) {
            return;
        }
        File::create(&path).unwrap().set_len(20 << 30).unwrap();
        let started = std::time::Instant::now();
        fingerprint(&path).unwrap();
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn a_missing_file_is_an_error() {
        let folder = tempfile::tempdir().unwrap();
        assert!(fingerprint(&folder.path().join("none")).is_err());
    }
}
