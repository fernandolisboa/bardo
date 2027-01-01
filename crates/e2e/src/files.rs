//! What a journey does to files outside Bardo, as a user does in Explorer
//! or as a full disk does by itself: `bardo-e2e file …`, `bardo-e2e disk …`.
//! No Bardo opens, so a journey may ask for them with Bardo on screen.

use std::io::{Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context as _, bail};
use serde_json::{Value, json};

/// The files `pattern` stands for: `*` in a piece of it, `**` in place of
/// one for every folder under it, at any depth.
pub fn find(pattern: &str) -> anyhow::Result<Vec<PathBuf>> {
    let path = Path::new(pattern);
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .with_context(|| format!("{pattern} names no file"))?;
    let mut found: Vec<PathBuf> = folders(path.parent())
        .iter()
        .flat_map(|folder| inside(folder))
        .filter(|path| !path.is_dir() && named(name, path))
        .collect();
    found.sort();
    Ok(found)
}

/// The folders `path` stands for, the same way.
fn folders(path: Option<&Path>) -> Vec<PathBuf> {
    let mut folders = vec![PathBuf::new()];
    for piece in path.into_iter().flat_map(Path::components) {
        let says = piece.as_os_str().to_string_lossy();
        folders = match &*says {
            "**" => folders.iter().flat_map(|one| under(one)).collect(),
            says if says.contains('*') => folders
                .iter()
                .flat_map(|one| inside(one))
                .filter(|path| path.is_dir() && named(says, path))
                .collect(),
            _ => folders.into_iter().map(|one| one.join(piece)).collect(),
        };
    }
    folders
}

/// What is in `folder`, nothing when it is not there.
fn inside(folder: &Path) -> Vec<PathBuf> {
    let folder = if folder == Path::new("") {
        Path::new(".")
    } else {
        folder
    };
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .collect()
}

/// `folder` and every folder under it.
fn under(folder: &Path) -> Vec<PathBuf> {
    let mut all = vec![folder.to_path_buf()];
    let mut next = 0;
    while let Some(folder) = all.get(next).cloned() {
        all.extend(inside(&folder).into_iter().filter(|path| path.is_dir()));
        next += 1;
    }
    all
}

fn named(pattern: &str, path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| matches(pattern, &name.to_string_lossy()))
}

/// Whether `name` is as `pattern` says, `*` being any run of letters.
fn matches(pattern: &str, name: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(mut rest) = name.strip_prefix(parts.next().unwrap_or_default()) else {
        return false;
    };
    let mut parts: Vec<&str> = parts.collect();
    let Some(last) = parts.pop() else {
        return rest.is_empty();
    };
    for part in parts {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

/// Where a file that is not there yet goes: its folder may have stars.
fn new_file(to: &str) -> anyhow::Result<PathBuf> {
    let path = Path::new(to);
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return Ok(path.to_path_buf());
    };
    match &folders(Some(folder))[..] {
        [one] => Ok(one.join(name)),
        found => bail!("{} folders are {}", found.len(), folder.display()),
    }
}

fn some(pattern: &str) -> anyhow::Result<Vec<PathBuf>> {
    let found = find(pattern)?;
    if found.is_empty() {
        bail!("no file {pattern}");
    }
    Ok(found)
}

/// `list <pattern> <file>` writes the names of what is there; `aside
/// <pattern> <folder>` puts files out of reach and `back <folder>`
/// puts them where they were; `remove <pattern>`; `copy <from> <to>`, over
/// what is there; `spoil <pattern>` leaves a file that is no picture and no
/// film under the same name; `grow <pattern> <MB>` makes a film so much
/// larger, and it plays the same.
pub fn file(arguments: &[String]) -> anyhow::Result<Value> {
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let done = match arguments[..] {
        // For a file that is gone: what is there, by name.
        ["list", pattern, to] => {
            let names: Vec<_> = find(pattern)?
                .iter()
                .filter_map(|path| Some(path.file_name()?.to_string_lossy().into_owned()))
                .collect();
            std::fs::write(to, names.join("\n") + "\n")?;
            names.len()
        }
        ["aside", pattern, to] => {
            let to = Path::new(to);
            std::fs::create_dir_all(to)?;
            let mut places = Vec::new();
            for (n, file) in some(pattern)?.into_iter().enumerate() {
                let kept = to.join(format!("{n}.kept"));
                std::fs::copy(&file, &kept)?;
                std::fs::remove_file(&file)?;
                places.push(json!({ "from": file, "kept": kept }));
            }
            std::fs::write(to.join("places.json"), serde_json::to_vec(&places)?)?;
            places.len()
        }
        ["back", from] => {
            let list = Path::new(from).join("places.json");
            let places: Vec<Value> = serde_json::from_slice(&std::fs::read(&list)?)?;
            for place in &places {
                let path = |key: &str| PathBuf::from(place[key].as_str().unwrap_or_default());
                std::fs::copy(path("kept"), path("from"))?;
            }
            places.len()
        }
        ["remove", pattern] => {
            let files = some(pattern)?;
            for file in &files {
                std::fs::remove_file(file)?;
            }
            files.len()
        }
        ["copy", from, to] => {
            let [from] = &some(from)?[..] else {
                bail!("{from} is more than one file");
            };
            let over = find(to)?;
            let over = match &over[..] {
                [] => vec![new_file(to)?],
                files => files.to_vec(),
            };
            for to in &over {
                std::fs::copy(from, to)?;
            }
            over.len()
        }
        // A whole folder, such as Bardo's data: what is left is a new user's.
        ["move", folder, to] => {
            std::fs::rename(folder, to).with_context(|| format!("moving {folder}"))?;
            1
        }
        ["spoil", pattern] => {
            let files = some(pattern)?;
            for file in &files {
                std::fs::write(file, "This is a note, not a picture and not a film.\n")?;
            }
            files.len()
        }
        ["grow", pattern, more] => {
            let more: u32 = more.parse().context("how many megabytes more")?;
            let files = some(pattern)?;
            for file in &files {
                let mut film = std::fs::OpenOptions::new().append(true).open(file)?;
                // An MP4's box of nothing, which every player steps over.
                let mut nothing = vec![0; 1 << 20];
                nothing[..4].copy_from_slice(&(1_u32 << 20).to_be_bytes());
                nothing[4..8].copy_from_slice(b"free");
                for _ in 0..more {
                    film.write_all(&nothing)?;
                }
            }
            files.len()
        }
        _ => bail!("file <list | aside | back | remove | copy | move | spoil | grow> …"),
    };
    Ok(json!({ "files": done }))
}

/// `fill <file> <MB>` takes the disk of `file` but so many megabytes;
/// `free <file>` gives them back. With none left, what other programs give
/// back is taken too until then, so that the disk stays full: a picture of
/// a few kilobytes would fit in it.
pub fn disk(arguments: &[String]) -> anyhow::Result<Value> {
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments[..] {
        ["fill", file, left] => {
            let left: u64 = left.parse().context("how many megabytes to leave")?;
            let mut taken = std::fs::File::create(file)?;
            let mut size = take(&mut taken)?;
            size = size.saturating_sub(left * 1_048_576);
            taken.set_len(size)?;
            if left == 0 {
                std::process::Command::new(std::env::current_exe()?)
                    .args(["disk", "hold", file])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()?;
            }
            Ok(json!({ "taken": size, "left_mb": left }))
        }
        // What `fill` leaves running: it ends once the file is gone.
        ["hold", file] => {
            let end = Instant::now() + Duration::from_secs(600);
            while Instant::now() < end {
                let Ok(mut taken) = std::fs::OpenOptions::new().write(true).open(file) else {
                    break;
                };
                take(&mut taken)?;
                drop(taken);
                std::thread::sleep(Duration::from_millis(50));
            }
            Ok(json!({ "held": file }))
        }
        ["free", file] => {
            std::fs::remove_file(file)?;
            Ok(json!({ "freed": file }))
        }
        _ => bail!("disk <fill <file> <MB> | free <file>>"),
    }
}

/// Grows `file` until its disk has no room, and says how large it got.
fn take(file: &mut std::fs::File) -> anyhow::Result<u64> {
    let mut size = file.metadata()?.len();
    if cfg!(windows) {
        // Windows gives a file its length on the disk at once.
        let mut step: u64 = 1 << 40;
        while step >= 1 << 12 {
            match file.set_len(size + step) {
                Ok(()) => size += step,
                Err(_) => step /= 2,
            }
        }
    } else {
        // Elsewhere a length takes nothing until it is written.
        file.seek(SeekFrom::End(0))?;
        let block = vec![0xA5; 1 << 16];
        while file.write_all(&block).is_ok() {}
        // The last block may have gone in part.
        size = file.metadata()?.len();
    }
    Ok(size)
}

/// Puts Windows in its light or dark mode, as its Settings do: the two values
/// of the user's profile, then the word to every window that they changed.
pub fn windows_mode(mode: &str) -> anyhow::Result<Value> {
    let light = match mode {
        "light" => 1,
        "dark" => 0,
        _ => bail!("windows-mode takes light or dark"),
    };
    if !cfg!(windows) {
        bail!("windows-mode changes Windows alone");
    }
    let script = format!(
        r#"$ErrorActionPreference = 'Stop'
$key = 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize'
if (-not (Test-Path $key)) {{ New-Item $key -Force | Out-Null }}
foreach ($name in 'AppsUseLightTheme', 'SystemUsesLightTheme') {{
    Set-ItemProperty $key $name {light} -Type DWord
}}
$user32 = Add-Type -PassThru -Namespace Bardo -Name User32 -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern IntPtr SendMessageTimeoutW(IntPtr to, uint message, UIntPtr with, string what, uint flags, uint wait, out UIntPtr answer);
'@
$answer = [UIntPtr]::Zero
[void]$user32::SendMessageTimeoutW([IntPtr]0xffff, 0x1A, [UIntPtr]::Zero, 'ImmersiveColorSet', 2, 2000, [ref]$answer)
"#
    );
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()?;
    anyhow::ensure!(
        output.status.success(),
        "Windows did not change its mode: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(json!({ "windows": mode }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_star_stands_for_any_letters() {
        for (pattern, name, is) in [
            ("scene-1.png", "scene-1.png", true),
            ("scene-1.png", "scene-10.png", false),
            ("scene-*.png", "scene-10.png", true),
            ("*drone*.mp4", "0f-drone over antennas.mp4", true),
            ("*drone*.mp4", "0f-drone over antennas.mov", false),
            ("*", "anything", true),
        ] {
            assert_eq!(matches(pattern, name), is, "{pattern} {name}");
        }
    }

    #[test]
    fn files_put_aside_come_back_where_they_were() {
        let dir = tempfile::tempdir().unwrap();
        let deep = dir.path().join("a/b");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("scene-1.png"), "one").unwrap();
        let pattern = format!("{}/**/scene-*.png", dir.path().display());
        let aside = dir.path().join("aside").display().to_string();
        let run = |words: &[&str]| file(&words.iter().map(|w| w.to_string()).collect::<Vec<_>>());
        run(&["aside", &pattern, &aside]).unwrap();
        assert!(!deep.join("scene-1.png").exists());
        assert!(run(&["remove", &pattern]).is_err());
        run(&["back", &aside]).unwrap();
        assert_eq!(std::fs::read(deep.join("scene-1.png")).unwrap(), b"one");
        run(&["grow", &pattern, "1"]).unwrap();
        for file in find(&pattern).unwrap() {
            assert!(std::fs::metadata(file).unwrap().len() > 1 << 20);
        }
        run(&["spoil", &pattern]).unwrap();
        assert_ne!(std::fs::read(deep.join("scene-1.png")).unwrap(), b"one");
    }

    #[test]
    fn a_new_file_goes_in_the_folder_its_stars_find() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().display().to_string();
        std::fs::create_dir(dir.path().join("The probe-1f")).unwrap();
        let to = new_file(&format!("{root}/The probe*/new.mp4")).unwrap();
        assert_eq!(to, dir.path().join("The probe-1f").join("new.mp4"));
        assert!(new_file(&format!("{root}/Another*/new.mp4")).is_err());
        std::fs::create_dir(dir.path().join("The probe-2f")).unwrap();
        assert!(new_file(&format!("{root}/The probe*/new.mp4")).is_err());
    }

    #[test]
    fn a_star_in_a_folder_stands_for_its_name() {
        let dir = tempfile::tempdir().unwrap();
        for one in ["first-1/a.mp4", "first-2/deep/b.mp4", "second/c.mp4"] {
            let file = dir.path().join(one);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "film").unwrap();
        }
        let found = |pattern: &str| -> Vec<String> {
            let found = find(&format!("{}/{pattern}", dir.path().display())).unwrap();
            let name = |path: PathBuf| path.file_name().unwrap().to_str().unwrap().to_owned();
            found.into_iter().map(name).collect()
        };
        assert_eq!(found("first-*/*.mp4"), ["a.mp4"]);
        assert_eq!(found("first-*/**/*.mp4"), ["a.mp4", "b.mp4"]);
        assert_eq!(found("**/*.mp4"), ["a.mp4", "b.mp4", "c.mp4"]);
        assert!(found("none/*.mp4").is_empty());
    }
}
