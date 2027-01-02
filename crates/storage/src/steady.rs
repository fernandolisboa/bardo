//! Large files written at the disk's own pace (#1082).
//!
//! What a program writes waits in the system's cache, gigabytes of it when
//! the file is large, and whatever is flushed to the same disk meanwhile
//! waits behind it. Every save in the database is flushed, and the screen
//! waits for saves: behind a package of 5 GB that was half a minute.

use std::fs::File;
use std::io::{self, Seek, SeekFrom, Write};
use std::path::Path;

/// The most a file leaves in the system's cache. Small enough that a save
/// made meanwhile waits for moments even on a slow disk (a third of a second
/// at 50 MB/s), large enough that the flushes do not slow the copy down.
const FLUSH_EVERY: u64 = 16 * 1024 * 1024;

/// A file that is flushed to the disk as it is written, a little at a time.
/// For any file whose size the user decides: a copied video, a package, a
/// backup. It counts for itself alone, so whoever writes many calls
/// [`SteadyFile::sync_all`] at the end of each: a thousand small ones pile up
/// like a large one.
#[derive(Debug)]
pub struct SteadyFile<F: Flushed = File> {
    file: F,
    unflushed: u64,
}

/// What a [`SteadyFile`] writes to: a file, or a test's stand-in.
pub trait Flushed: Write + Seek {
    /// Waits until what was written is on the disk.
    fn flush_to_disk(&self) -> io::Result<()>;
}

impl Flushed for File {
    fn flush_to_disk(&self) -> io::Result<()> {
        self.sync_data()
    }
}

impl SteadyFile {
    /// Creates the file at `path`, or empties the one there.
    pub fn create(path: &Path) -> io::Result<Self> {
        File::create(path).map(Self::over)
    }

    /// Waits until the whole file is on the disk.
    pub fn sync_all(&mut self) -> io::Result<()> {
        self.file.sync_all()?;
        self.unflushed = 0;
        Ok(())
    }
}

impl<F: Flushed> SteadyFile<F> {
    fn over(file: F) -> Self {
        Self { file, unflushed: 0 }
    }
}

impl<F: Flushed> Write for SteadyFile<F> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        // One call never brings more than a flush's worth either.
        let most = usize::try_from(FLUSH_EVERY - self.unflushed).unwrap_or(usize::MAX);
        let written = self.file.write(&bytes[..bytes.len().min(most)])?;
        self.unflushed += written as u64;
        if self.unflushed >= FLUSH_EVERY {
            self.file.flush_to_disk()?;
            self.unflushed = 0;
        }
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl<F: Flushed> Seek for SteadyFile<F> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.file.seek(to)
    }
}

/// Copies a file with the time it was last changed, like `fs::copy`, and
/// waits until the copy is on the disk.
pub(crate) fn copy(from: &Path, to: &Path) -> io::Result<()> {
    let mut original = File::open(from)?;
    let mut copy = SteadyFile::create(to)?;
    io::copy(&mut original, &mut copy)?;
    if let Ok(changed) = original.metadata()?.modified() {
        // A drive that keeps no such time still has the copy.
        let _ = copy.file.set_modified(changed);
    }
    copy.sync_all()
}

#[cfg(test)]
thread_local! {
    /// How many files this thread let go with a part still in the cache.
    pub(crate) static LEFT_IN_THE_CACHE: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
impl<F: Flushed> Drop for SteadyFile<F> {
    fn drop(&mut self) {
        if self.unflushed > 0 {
            LEFT_IN_THE_CACHE.set(LEFT_IN_THE_CACHE.get() + 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// Notes how much was waiting at its fullest.
    #[derive(Default)]
    struct Disk {
        bytes: RefCell<io::Cursor<Vec<u8>>>,
        waiting: Cell<u64>,
        most: Cell<u64>,
        fails: bool,
    }

    impl Write for Disk {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let written = self.bytes.get_mut().write(bytes)?;
            self.waiting.set(self.waiting.get() + written as u64);
            self.most.set(self.most.get().max(self.waiting.get()));
            Ok(written)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Seek for Disk {
        fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
            self.bytes.get_mut().seek(to)
        }
    }

    impl Flushed for Disk {
        fn flush_to_disk(&self) -> io::Result<()> {
            self.waiting.set(0);
            match self.fails {
                true => Err(io::Error::other("the disk is full")),
                false => Ok(()),
            }
        }
    }

    #[test]
    fn a_large_file_never_leaves_more_than_a_little_in_the_cache() {
        let bytes: Vec<u8> = (0..3 * FLUSH_EVERY + 5).map(|at| at as u8).collect();
        // In pieces, as a copy comes, and in one, as a whole file does.
        for piece in [1024 * 1024 - 1, bytes.len()] {
            let mut file = SteadyFile::over(Disk::default());
            for part in bytes.chunks(piece) {
                file.write_all(part).unwrap();
            }
            assert_eq!(file.file.most.get(), FLUSH_EVERY);
            assert_eq!(file.file.waiting.get(), 5);
            assert!(*file.file.bytes.borrow().get_ref() == bytes);
        }
    }

    #[test]
    fn a_disk_that_refuses_stops_the_writing() {
        let mut file = SteadyFile::over(Disk {
            fails: true,
            ..Disk::default()
        });
        file.write_all(&[0; 1024]).unwrap();
        assert!(file.write_all(&vec![0; FLUSH_EVERY as usize]).is_err());
    }
}
