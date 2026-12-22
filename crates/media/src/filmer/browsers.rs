//! The browsers Bardo knows where to find. Any other built on Chromium can
//! be given by its path; Opera is left out both ways.

use std::path::{Path, PathBuf};

/// A browser on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BrowserProgram {
    pub name: String,
    pub path: PathBuf,
}

impl BrowserProgram {
    /// The browser at `path`, by the name it is known by or its file's.
    pub(super) fn at(path: &Path) -> BrowserProgram {
        found()
            .into_iter()
            .find(|known| known.path == path)
            .unwrap_or_else(|| BrowserProgram {
                name: path
                    .file_stem()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy()
                    .into_owned(),
                path: path.to_owned(),
            })
    }
}

/// Where each browser usually is, in the order *Automatic* tries them:
/// folder variable, then the path in it.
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
        "ProgramFiles(x86)",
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
        "Helium",
        "LOCALAPPDATA",
        r"imput\Helium\Application\chrome.exe",
    ),
    (
        "Helium",
        "ProgramFiles",
        r"imput\Helium\Application\chrome.exe",
    ),
];

/// For development: Bardo ships for Windows.
#[cfg(not(windows))]
const PLACES: &[(&str, &str, &str)] = &[
    ("Edge", "", "/usr/bin/microsoft-edge"),
    ("Chrome", "", "/usr/bin/google-chrome"),
    ("Chromium", "", "/usr/bin/chromium"),
];

/// The browsers in their usual places, each once, none of them tested.
pub fn found() -> Vec<BrowserProgram> {
    let mut found: Vec<BrowserProgram> = Vec::new();
    for (name, variable, path) in PLACES {
        let folder = match std::env::var_os(variable) {
            Some(folder) => PathBuf::from(folder),
            None if variable.is_empty() => PathBuf::new(),
            None => continue,
        };
        let path = folder.join(path);
        if path.is_file() && !found.iter().any(|known| known.name == *name) {
            found.push(BrowserProgram {
                name: (*name).to_owned(),
                path,
            });
        }
    }
    found
}

/// Whether a program is Opera by its file or its folders: `opera.exe`,
/// `Opera GX\...`.
pub(super) fn is_opera(program: &Path) -> bool {
    program.components().any(|part| {
        let part = part.as_os_str().to_string_lossy().to_lowercase();
        part.split(|c: char| !c.is_alphanumeric())
            .any(|word| word == "opera")
    })
}

/// Whether a browser says it is Opera, wherever it is.
pub(super) fn is_opera_agent(agent: &str) -> bool {
    agent.contains("OPR/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opera_is_known_by_its_name() {
        for path in [
            "C:/Users/me/AppData/Local/Programs/Opera/opera.exe",
            "/opt/Opera GX/launcher",
            "/usr/bin/opera-stable",
        ] {
            assert!(is_opera(Path::new(path)), "{path}");
        }
        assert!(!is_opera(Path::new("/home/operator/chrome")));
        assert!(is_opera_agent(
            "Mozilla/5.0 Chrome/140.0.0.0 Safari/537.36 OPR/124.0.0.0"
        ));
    }
}
