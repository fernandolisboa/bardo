//! The Blender the user installed: where it is and which versions Bardo
//! draws with. Never bundled, updated or changed.

use std::path::{Path, PathBuf};

/// A Blender on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BlenderProgram {
    /// *Blender 5.2*, from the folder its own files are in.
    pub name: String,
    pub path: PathBuf,
    /// Its version as that folder tells it, before it was started.
    pub version: Option<Version>,
}

/// A version's first two numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32);

impl Version {
    /// `5.2`, `5.2.6 LTS` or `Blender 5.2.6 LTS`.
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.strip_prefix("Blender ").unwrap_or(text);
        let mut numbers = text.split(|c: char| !c.is_ascii_digit());
        Some(Version(
            numbers.next()?.parse().ok()?,
            numbers.next()?.parse().ok()?,
        ))
    }

    /// 4.5 LTS, and 5.2 LTS or newer. One Bardo does not know yet is
    /// offered: its test says whether it draws.
    pub fn is_supported(self) -> bool {
        self == Version(4, 5) || self >= Version(5, 2)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.0, self.1)
    }
}

const EXECUTABLE: &str = if cfg!(windows) {
    "blender.exe"
} else {
    "blender"
};

impl BlenderProgram {
    /// The Blender at `path`: its program, or the launcher beside it that
    /// Windows opens it with.
    pub fn at(path: &Path) -> BlenderProgram {
        let path = Self::program_of(path);
        let version = path.parent().and_then(own_version);
        BlenderProgram {
            name: version.map_or_else(|| "Blender".to_owned(), |v| format!("Blender {v}")),
            path,
            version,
        }
    }

    /// The program itself, by its name alone: the disk is not read.
    pub fn program_of(path: &Path) -> PathBuf {
        match path.file_stem().and_then(|name| name.to_str()) {
            Some("blender-launcher") => path.with_file_name(EXECUTABLE),
            _ => path.to_owned(),
        }
    }

    /// Whether it is older than what Bardo draws with, or between the two.
    pub fn is_unsupported(&self) -> bool {
        self.version.is_some_and(|version| !version.is_supported())
    }

    /// The Python that comes with it, in the folder named by its version.
    #[cfg(windows)]
    pub(super) fn python(&self) -> Option<PathBuf> {
        let home = self.path.parent()?;
        let python = home
            .join(own_version(home)?.to_string())
            .join("python")
            .join("bin")
            .join("python.exe");
        python.is_file().then_some(python)
    }
}

/// The version a Blender's folder holds the files of.
fn own_version(home: &Path) -> Option<Version> {
    std::fs::read_dir(home)
        .ok()?
        .flatten()
        .filter(|entry| entry.path().join("scripts").is_dir())
        .filter_map(|entry| {
            let name = entry.file_name();
            let version = Version::parse(name.to_str()?)?;
            (version.to_string() == name.to_str()?).then_some(version)
        })
        .max()
}

/// The Blenders where its installer puts them, newest first; those Bardo
/// does not draw with last.
pub fn found() -> Vec<BlenderProgram> {
    let mut found: Vec<BlenderProgram> = homes()
        .into_iter()
        .flat_map(|home| in_folder(&home))
        .collect();
    found.sort_by_key(|blender| std::cmp::Reverse((!blender.is_unsupported(), blender.version)));
    found
}

fn in_folder(home: &Path) -> Vec<BlenderProgram> {
    std::fs::read_dir(home)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path().join(EXECUTABLE))
        .filter(|program| program.is_file())
        .map(|program| BlenderProgram::at(&program))
        .collect()
}

#[cfg(windows)]
fn homes() -> Vec<PathBuf> {
    std::env::var_os("ProgramFiles")
        .map(|folder| PathBuf::from(folder).join("Blender Foundation"))
        .into_iter()
        .collect()
}

/// For development: the archives of blender.org, unpacked side by side.
#[cfg(not(windows))]
fn homes() -> Vec<PathBuf> {
    vec![PathBuf::from("/opt/blender")]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_reads_from_a_folder_and_from_what_blender_says() {
        assert_eq!(Version::parse("5.2"), Some(Version(5, 2)));
        assert_eq!(Version::parse("Blender 4.5.18 LTS"), Some(Version(4, 5)));
        assert_eq!(Version::parse("Blender"), None);
        let supported: Vec<bool> = [(4, 2), (4, 5), (5, 0), (5, 1), (5, 2), (5, 3), (6, 0)]
            .map(|(major, minor)| Version(major, minor).is_supported())
            .to_vec();
        assert_eq!(supported, [false, true, false, false, true, true, true]);
    }

    fn installed(home: &Path, folder: &str, version: &str) -> PathBuf {
        let home = home.join(folder);
        std::fs::create_dir_all(home.join(version).join("scripts")).unwrap();
        std::fs::create_dir_all(home.join("license")).unwrap();
        let program = home.join(EXECUTABLE);
        std::fs::write(&program, "").unwrap();
        program
    }

    #[test]
    fn a_blender_is_named_by_the_folder_of_its_own_files() {
        let home = tempfile::tempdir().unwrap();
        installed(home.path(), "Blender 4.2", "4.2");
        let newest = installed(home.path(), "Blender 5.3", "5.3");
        std::fs::create_dir(home.path().join("empty")).unwrap();
        let mut found = in_folder(home.path());
        found.sort_by_key(|blender| blender.version);
        assert_eq!(found.len(), 2);
        assert!(found[0].is_unsupported());
        assert_eq!(found[1].name, "Blender 5.3");
        assert!(!found[1].is_unsupported());
        let launcher = newest.with_file_name("blender-launcher.exe");
        assert_eq!(BlenderProgram::at(&launcher).path, newest);
        let elsewhere = BlenderProgram::at(Path::new("/nowhere/blender"));
        assert_eq!(
            (elsewhere.version, elsewhere.is_unsupported()),
            (None, false)
        );
    }
}
