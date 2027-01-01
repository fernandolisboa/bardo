//! What a journey does to files outside Bardo, as a user does in Explorer
//! or as a full disk does by itself: `bardo-e2e file …`, `bardo-e2e disk …`.
//! No Bardo opens, so a journey may ask for them with Bardo on screen.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail};
use serde_json::{Value, json};

/// The files `pattern` stands for: `*` in its last piece, `**/` before it
/// for every folder under it.
pub fn find(pattern: &str) -> anyhow::Result<Vec<PathBuf>> {
    let path = Path::new(pattern);
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .with_context(|| format!("{pattern} names no file"))?;
    let mut folder = path.parent().unwrap_or(Path::new("."));
    let deep = folder.ends_with("**");
    if deep {
        folder = folder.parent().unwrap_or(Path::new("."));
    }
    let mut found = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                if deep {
                    folders.push(path);
                }
            } else if matches(name, &entry.file_name().to_string_lossy()) {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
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

fn some(pattern: &str) -> anyhow::Result<Vec<PathBuf>> {
    let found = find(pattern)?;
    if found.is_empty() {
        bail!("no file {pattern}");
    }
    Ok(found)
}

/// `aside <pattern> <folder>` puts files out of reach and `back <folder>`
/// puts them where they were; `remove <pattern>`; `copy <from> <to>`, over
/// what is there; `spoil <pattern>` leaves a file that is no picture and no
/// film under the same name.
pub fn file(arguments: &[String]) -> anyhow::Result<Value> {
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let done = match arguments[..] {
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
                [] => vec![PathBuf::from(to)],
                files => files.to_vec(),
            };
            for to in &over {
                std::fs::copy(from, to)?;
            }
            over.len()
        }
        ["spoil", pattern] => {
            let files = some(pattern)?;
            for file in &files {
                std::fs::write(file, "This is a note, not a picture and not a film.\n")?;
            }
            files.len()
        }
        _ => bail!("file <aside | back | remove | copy | spoil> …"),
    };
    Ok(json!({ "files": done }))
}

/// `fill <file> <MB>` takes the disk of `file` but so many megabytes;
/// `free <file>` gives them back.
pub fn disk(arguments: &[String]) -> anyhow::Result<Value> {
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments[..] {
        ["fill", file, left] => {
            let left: u64 = left.parse().context("how many megabytes to leave")?;
            let mut taken = std::fs::File::create(file)?;
            let mut size = take(&mut taken)?;
            size = size.saturating_sub(left * 1_048_576);
            taken.set_len(size)?;
            Ok(json!({ "taken": size, "left_mb": left }))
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
    let mut size = 0;
    if cfg!(windows) {
        // Windows gives a file its length on the disk at once.
        let mut step: u64 = 1 << 40;
        while step >= 1 << 20 {
            match file.set_len(size + step) {
                Ok(()) => size += step,
                Err(_) => step /= 2,
            }
        }
    } else {
        // Elsewhere a length takes nothing until it is written.
        let block = vec![0xA5; 1 << 20];
        while file.write_all(&block).is_ok() {
            size += block.len() as u64;
        }
    }
    Ok(size)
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
        run(&["spoil", &pattern]).unwrap();
        assert_ne!(std::fs::read(deep.join("scene-1.png")).unwrap(), b"one");
    }
}
