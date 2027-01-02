//! What a QA run does to the computer around Bardo, on a throwaway machine
//! only: the data of an older release put in place as it left it, a Bardo
//! that starts over, a key deleted by hand, a policy of Edge's, a drive
//! that fills, the Recycle Bin's size. Without `BARDO_QA_RUN`, which only the
//! runner and the local player set, none of it does anything.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context as _, anyhow, bail, ensure};
use bardo_domain::{PROJECT_MANIFEST, ProfileId, ProjectId, Provider};
use bardo_storage::DataPaths;
use rusqlite::Connection;
use serde_json::{Value, json};

use crate::{accounts, look_at};

/// Where the data of older releases is: backups each made of its own
/// showcase (`e2e/qa/profiles/README.md`).
const PROFILES: &str = "e2e/qa/profiles";

/// What the stand-in of Claude Code answers from, behind a `claude.cmd`.
const WRITES_PROSE: &str = "crates/ai/tests/fixtures/claude-plan/write-prose";

pub fn in_a_run() -> anyhow::Result<()> {
    ensure!(
        std::env::var_os("BARDO_QA_RUN").is_some(),
        "this changes the computer: only in a QA run (BARDO_QA_RUN)"
    );
    Ok(())
}

/// Takes all of Bardo's data away, as on a computer it was never on. The
/// projects' folders and what is in the keychain stay: another copy's.
pub fn start_over() -> anyhow::Result<Value> {
    in_a_run()?;
    let paths = DataPaths::local_default()?;
    let data = paths.database.parent().context("no data folder")?;
    for folder in [data, paths.local.as_path()] {
        if folder.exists() {
            std::fs::remove_dir_all(folder)
                .with_context(|| format!("removing {}", folder.display()))?;
        }
    }
    Ok(json!({ "removed": [data, &paths.local] }))
}

/// Puts the data `release` left in place of Bardo's, untouched by this
/// version, then runs `changes` on it: what its user had set otherwise.
pub fn seed_release(release: &str, changes: &[String]) -> anyhow::Result<Value> {
    let file = Path::new(PROFILES).join(format!("{release}.zip"));
    let file = std::fs::File::open(&file).with_context(|| format!("no {}", file.display()))?;
    start_over()?;
    let paths = DataPaths::local_default()?;
    let base = bardo_storage::folder_places(bardo_storage::data_home(), paths.projects.clone())
        .default_base()
        .path;
    std::fs::create_dir_all(paths.database.parent().context("no data folder")?)?;
    let mut archive = zip::ZipArchive::new(file)?;
    let mut entry = archive.by_name("bardo.db")?;
    let mut database = Vec::new();
    entry.read_to_end(&mut database)?;
    drop(entry);
    std::fs::write(&paths.database, database)?;

    let db = Connection::open(&paths.database)?;
    let folders = moved_folders(&db, &base)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let name = entry.enclosed_name().context("a path out of the backup")?;
        let mut parts = name.components();
        let root = parts.next().map(|part| part.as_os_str().to_owned());
        let to = match root.as_ref().and_then(|root| root.to_str()) {
            Some("projects") => paths.projects.join(parts.as_path()),
            Some("folders") => {
                let id = parts.next().context("no project")?.as_os_str().to_owned();
                let id = id.to_str().context("no project")?;
                let found = folders.iter().find(|(project, _)| project == id);
                match found {
                    Some((_, folder)) => folder.join(parts.as_path()),
                    None => continue,
                }
            }
            _ => continue,
        };
        if entry.is_dir() {
            continue;
        }
        std::fs::create_dir_all(to.parent().context("no folder")?)?;
        // The profiles come from a build of its own, whose folders an installed
        // Bardo takes for another's.
        if to.file_name().is_some_and(|name| name == PROJECT_MANIFEST) {
            let mut manifest: Value = serde_json::from_reader(&mut entry)?;
            manifest["data_home"] = json!(bardo_storage::data_home().folder());
            std::fs::write(&to, serde_json::to_vec_pretty(&manifest)?)?;
            continue;
        }
        std::io::copy(&mut entry, &mut std::fs::File::create(&to)?)?;
    }
    for change in changes {
        db.execute_batch(change)
            .with_context(|| format!("running {change}"))?;
    }
    Ok(json!({ "release": release, "folders": folders.len() }))
}

/// Each project's folder, moved from the computer the backup was made on to
/// `base` on this one.
fn moved_folders(db: &Connection, base: &Path) -> anyhow::Result<Vec<(String, PathBuf)>> {
    let has = |table: &str| -> rusqlite::Result<bool> {
        db.query_row(
            "SELECT count(*) > 0 FROM sqlite_master WHERE name = ?1",
            [table],
            |row| row.get(0),
        )
    };
    if !has("project")? {
        return Ok(Vec::new());
    }
    let mut folders = Vec::new();
    let mut statement = db.prepare("SELECT id, folder FROM project WHERE folder IS NOT NULL")?;
    let rows: Vec<(String, String)> = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (id, folder) in rows {
        let name = folder.rsplit('/').next().context("no folder")?;
        let to = base.join(name);
        db.execute(
            "UPDATE project SET folder = ?2 WHERE id = ?1",
            (&id, to.to_string_lossy()),
        )?;
        folders.push((id, to));
    }
    Ok(folders)
}

/// Writes in Bardo's database, open or closed: a state no screen leads to.
pub fn set(sql: &str) -> anyhow::Result<Value> {
    in_a_run()?;
    let db = Connection::open(bardo_storage::default_database_path()?)?;
    db.execute_batch(sql)?;
    Ok(json!({ "changed": db.changes() }))
}

/// Another Bardo on the same data for `seconds`, as a second window is to
/// the first, with no window of its own to cover it.
fn second_bardo(seconds: u64) -> anyhow::Result<()> {
    let mut other = Command::new(std::env::current_exe()?);
    other
        .args(["stay-open", &seconds.min(90).to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        other.creation_flags(CREATE_NO_WINDOW);
    }
    other.spawn()?;
    Ok(())
}

/// What may be done while Bardo is open, for it never opens its data.
pub fn machine(what: &[String]) -> anyhow::Result<Value> {
    in_a_run()?;
    let words: Vec<&str> = what.iter().map(String::as_str).collect();
    match words[..] {
        ["forget-key", provider] => forget_key(provider, None)?,
        ["forget-key", provider, project] => forget_key(provider, Some(project))?,
        ["forget-keys"] => forget_keys()?,
        ["edge-debugging", on @ ("on" | "off")] => edge_debugging(on == "on")?,
        ["recycle-bin", size] => recycle_bin(size)?,
        ["recycled", to, path] => write(to, &contents(&kept_in_the_bin(&recycled(path)?))?)?,
        ["claude-launcher", folder] => claude_launcher(Path::new(folder))?,
        ["drive", "add", letter, megabytes] => add_drive(letter, megabytes.parse()?)?,
        ["drive", "fill", folder] => fill(Path::new(folder))?,
        ["drive", "empty", folder] => std::fs::remove_file(Path::new(folder).join(FILLER))?,
        ["keys", to] => write(to, &keychain()?)?,
        ["rows", to, sql] => {
            let database = bardo_storage::default_database_path()?;
            write(to, &look_at::rows(&database, sql)?)?;
        }
        ["job-times", to] => write(to, &job_times(&bardo_storage::default_database_path()?)?)?,
        ["look-in", to, path] => write(to, &contents(Path::new(path))?)?,
        ["read-in", to, path, part] => {
            let (_, bytes) = parts(Path::new(path))?
                .into_iter()
                .find(|(name, _)| name == part)
                .with_context(|| format!("no {part} in {path}"))?;
            write(to, &String::from_utf8_lossy(&bytes))?;
        }
        ["list", to, path] => write(to, &listed(Path::new(path))?)?,
        ["search", to, text, ref places @ ..] if !places.is_empty() => {
            write(to, &searched(text, places)?)?;
        }
        ["move", from, to] => move_to(&the_one(from)?, Path::new(to))
            .with_context(|| format!("moving {from} to {to}"))?,
        ["remove", path] => remove(Path::new(path))?,
        ["copy", from, to] => {
            std::fs::create_dir_all(Path::new(to).parent().context("no folder")?)?;
            std::fs::copy(from, to).with_context(|| format!("copying {from} to {to}"))?;
        }
        ["sent", to, cassettes] => write(to, &crate::sent::sent(Path::new(cassettes))?)?,
        ["addresses", to] => write(to, &crate::sent::named(Path::new("."))?)?,
        ["never-send", cassettes, ref texts @ ..] => {
            crate::sent::never_send(Path::new(cassettes), texts)?;
        }
        ["big-file", to, megabytes] => big_file(Path::new(to), megabytes.parse()?)?,
        ["asked", to, log] => write(to, &asked(&whole_log(Path::new(log))?)?)?,
        ["last-asked", to, log] => write(to, &last_asked(&whole_log(Path::new(log))?)?)?,
        ["write", to, text] => write(to, text)?,
        ["stand-in", "at", to, ref scenarios @ ..] => {
            accounts::stand_in_at(Path::new(to), scenarios)?;
        }
        ["stand-in", program, ref scenarios @ ..] => accounts::stand_in(program, scenarios)?,
        ["uninstall", program] => accounts::uninstall(program)?,
        ["wait", seconds] => {
            let seconds = seconds.parse::<u64>()?.min(90);
            std::thread::sleep(std::time::Duration::from_secs(seconds));
        }
        ["second-bardo", seconds] => second_bardo(seconds.parse()?)?,
        ["programs", to] => write(to, &accounts::programs()?)?,
        ["sign-in", plan, minutes] => accounts::sign_in(plan, minutes.parse()?)?,
        ["browser-answers", "denied"] => accounts::browser_answers(None)?,
        ["browser-answers", "allowed", account] => accounts::browser_answers(Some(account))?,
        ["close-browser"] => accounts::close_browser()?,
        ["setup-choices", file] => setup_choices(file)?,
        ["opened", to] => write(to, &(accounts::opened()?.join("\n") + "\n"))?,
        ["running", to, ref names @ ..] => write(to, &accounts::running(names)?)?,
        ["bin-list", to] => write(to, &binned()?)?,
        ["bin-restore", name] => restore_from_bin(name)?,
        ["bin-empty"] => trash::os_limited::purge_all(trash::os_limited::list()?)?,
        _ => bail!("no such change: machine {}", words.join(" ")),
    }
    Ok(json!({ "done": words.join(" ") }))
}

/// What the installer leaves for Bardo's first start after a settings file
/// was picked on its page.
fn setup_choices(file: &str) -> anyhow::Result<()> {
    let to = bardo_storage::default_setup_choices_path()?;
    std::fs::create_dir_all(to.parent().context("no folder")?)?;
    let text = format!("background_agent = false\nsettings_file = '''{file}'''\n");
    Ok(std::fs::write(to, text)?)
}

fn write(to: &str, text: &str) -> anyhow::Result<()> {
    std::fs::create_dir_all(Path::new(to).parent().context("no folder")?)?;
    Ok(std::fs::write(to, text)?)
}

/// The log of the run up to its last whole line. Bardo may be writing it:
/// on Windows it cannot be read in that moment.
fn whole_log(log: &Path) -> anyhow::Result<String> {
    let mut tries = 0;
    let mut text = loop {
        match std::fs::read_to_string(log) {
            Ok(text) => break text,
            Err(_) if tries < 20 => tries += 1,
            Err(error) => return Err(error).with_context(|| format!("reading {}", log.display())),
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    text.truncate(text.rfind('\n').map_or(0, |end| end + 1));
    Ok(text)
}

/// Where a request to write has its words: the instructions first.
const SAID: [&str; 5] = ["/system", "/instructions", "/prompt", "/text", "/input"];

/// The sentences of a request, in its order, without the form its answer takes.
fn words_of(body: &Value) -> Vec<&str> {
    match body {
        Value::String(text) if text.trim().contains(' ') => vec![text],
        Value::Array(items) => items.iter().flat_map(words_of).collect(),
        Value::Object(fields) => (fields.iter())
            .filter(|(name, _)| *name != "output_config")
            .flat_map(|(_, field)| words_of(field))
            .collect(),
        _ => Vec::new(),
    }
}

/// The last request that was not a read, whole: what a screen does not show
/// of it.
fn last_asked(log: &str) -> anyhow::Result<String> {
    let mut last = None;
    for line in log.lines().filter(|line| !line.trim().is_empty()) {
        let entry: bardo_replay::Entry = serde_json::from_str(line)?;
        if entry.method != "GET" {
            last = Some(entry);
        }
    }
    let last = last.context("nothing was asked")?;
    let mut said = format!("{} {}{}\n", last.method, last.host, last.path);
    for text in words_of(&last.body) {
        said.push_str(&format!("\n{text}\n"));
    }
    Ok(said)
}

/// What was asked of each provider, one line a request, from the log of the
/// run: how many there were is for who reads it to say. Reads alone (a job
/// looked at while it goes) are counted, for there may be any number.
fn asked(log: &str) -> anyhow::Result<String> {
    let (mut sent, mut read) = (Vec::new(), std::collections::BTreeMap::new());
    for line in log.lines().filter(|line| !line.trim().is_empty()) {
        let entry: bardo_replay::Entry = serde_json::from_str(line)?;
        let place = format!("{}{}", entry.host, entry.path);
        if entry.method == "GET" {
            *read.entry(place).or_insert(0) += 1;
            continue;
        }
        let about = SAID
            .iter()
            .filter_map(|field| entry.body.pointer(field)?.as_str())
            .find_map(|text| text.lines().find(|line| !line.trim().is_empty()))
            .unwrap_or_default();
        let about: String = about.chars().take(90).collect();
        sent.push(format!(
            "{}. {} {place} {about}",
            sent.len() + 1,
            entry.method
        ));
    }
    let read: Vec<String> = (read.iter())
        .map(|(place, times)| format!("GET {place}, {times} times"))
        .collect();
    Ok(format!(
        "Sent: {}\n{}\n\nOnly read:\n{}\n",
        sent.len(),
        sent.join("\n"),
        read.join("\n")
    ))
}

/// The names of what Bardo keeps in the keychain, never a value.
fn keychain() -> anyhow::Result<String> {
    let mut names: Vec<String> = if cfg!(windows) {
        let list = std::process::Command::new("cmdkey").arg("/list").output()?;
        String::from_utf8_lossy(&list.stdout)
            .lines()
            .filter_map(|line| line.find("Bardo/").map(|at| line[at..].trim().to_owned()))
            .collect()
    } else {
        let file = PathBuf::from(std::env::var_os("BARDO_QA_SECRETS").context("no keys' file")?);
        let mut found = Vec::new();
        for entry in std::fs::read_dir(file.parent().context("no folder")?)? {
            let entry = entry?.path();
            if entry.is_file() && entry.file_stem() == file.file_stem() {
                let kept: serde_json::Map<String, Value> =
                    serde_json::from_slice(&std::fs::read(entry)?)?;
                found.extend(kept.into_iter().map(|(name, _)| name));
            }
        }
        found
    };
    names.sort();
    Ok(format!("{} saved\n{}\n", names.len(), names.join("\n")))
}

/// Every file `path` holds, a package's or a folder's, with its bytes.
fn parts(path: &Path) -> anyhow::Result<Vec<(String, Vec<u8>)>> {
    if path.is_dir() {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(path)? {
            let entry = entry?.path();
            let name = entry
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            if entry.is_dir() {
                for (inside, bytes) in parts(&entry)? {
                    found.push((format!("{name}/{inside}"), bytes));
                }
            } else {
                found.push((name, std::fs::read(&entry)?));
            }
        }
        return Ok(found);
    }
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let Ok(mut archive) = zip::ZipArchive::new(std::io::Cursor::new(&bytes)) else {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        return Ok(vec![(name, bytes)]);
    };
    let mut found = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        if !entry.is_dir() {
            let mut inside = Vec::new();
            entry.read_to_end(&mut inside)?;
            let name = entry.name()?.into_owned();
            found.push((name, inside));
        }
    }
    Ok(found)
}

/// What 7-Zip and a SQLite browser show of a package, a backup or a folder.
fn contents(path: &Path) -> anyhow::Result<String> {
    let mut all = parts(path)?;
    all.sort_by(|a, b| a.0.cmp(&b.0));
    let mut said = format!("{}: {} files\n", path.display(), all.len());
    for (name, bytes) in &all {
        said += &format!("{name}  {} bytes\n", bytes.len());
        if bytes.starts_with(b"SQLite format 3\0") {
            let copy = tempfile::NamedTempFile::new()?;
            std::fs::write(copy.path(), bytes)?;
            let db = Connection::open(copy.path())?;
            let mut tables =
                db.prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")?;
            let tables: Vec<String> = tables
                .query_map([], |row| row.get(0))?
                .collect::<Result<_, _>>()?;
            for table in tables {
                let rows: i64 =
                    db.query_row(&format!("SELECT count(*) FROM \"{table}\""), [], |row| {
                        row.get(0)
                    })?;
                said += &format!("    table {table}: {rows} rows\n");
            }
        }
    }
    Ok(said)
}

/// Every folder and file of `path` with its size, none of them opened: what
/// Explorer shows, also of a file that is being copied.
fn listed(path: &Path) -> anyhow::Result<String> {
    let mut said = format!("{}\n", path.display());
    let mut found: Vec<PathBuf> = Vec::new();
    let mut waiting = vec![path.to_owned()];
    while let Some(folder) = waiting.pop() {
        for entry in std::fs::read_dir(&folder)? {
            let entry = entry?.path();
            if entry.is_dir() {
                waiting.push(entry.clone());
            }
            found.push(entry);
        }
    }
    found.sort();
    for entry in found {
        let name = entry.strip_prefix(path)?.display();
        // One that went since the folder was read is left out.
        let Ok(about) = entry.metadata() else {
            continue;
        };
        said += &if about.is_dir() {
            format!("{name}  (folder)\n")
        } else {
            format!("{name}  {} bytes\n", about.len())
        };
    }
    Ok(said)
}

/// `path` with a folder named `Start*`, as Bardo names a video's by its
/// title and its id, as the one folder whose name starts so.
fn named(path: &Path) -> anyhow::Result<PathBuf> {
    let mut whole = PathBuf::new();
    for part in path.components() {
        let name = part.as_os_str().to_string_lossy();
        let Some(start) = name.strip_suffix('*') else {
            whole.push(part);
            continue;
        };
        let mut found = Vec::new();
        for entry in std::fs::read_dir(&whole)? {
            let entry = entry?;
            if entry.file_name().to_string_lossy().starts_with(start) {
                found.push(entry.path());
            }
        }
        ensure!(found.len() == 1, "{name}: {} folders", found.len());
        whole = found.remove(0);
    }
    Ok(whole)
}

/// Looks for `text` in every file of `places`, and in their names.
fn searched(text: &str, places: &[&str]) -> anyhow::Result<String> {
    let mut said = String::new();
    for place in places {
        let all = parts(Path::new(place))?;
        let found: Vec<&str> = all
            .iter()
            .filter(|(name, bytes)| {
                name.contains(text) || bytes.windows(text.len()).any(|at| at == text.as_bytes())
            })
            .map(|(name, _)| name.as_str())
            .collect();
        let verdict = if found.is_empty() {
            "not found".to_owned()
        } else {
            format!("FOUND in {}", found.join(", "))
        };
        said += &format!("{place}: {} files read, \"{text}\" {verdict}\n", all.len());
    }
    Ok(said)
}

/// What each finished job was, and the seconds from its start in the queue to
/// its end: no screen says how long a piece of work took.
fn job_times(database: &Path) -> anyhow::Result<String> {
    let said = look_at::query(
        database,
        "SELECT group_concat(kind || ' of \"' || coalesce(video_title, '') || '\": ' \
         || round((julianday(updated_at) - julianday(created_at)) * 86400, 1) || ' s', char(10)) \
         FROM (SELECT * FROM job WHERE state = 'done' ORDER BY updated_at)",
    )?;
    Ok(said.as_str().unwrap_or("no job ended").to_owned() + "\n")
}

/// Moves a file or a folder, to another drive too, where it is copied first.
fn move_to(from: &Path, to: &Path) -> anyhow::Result<()> {
    let drive = |path: &Path| match path.components().next() {
        Some(std::path::Component::Prefix(drive)) => Some(drive.as_os_str().to_owned()),
        _ => None,
    };
    match std::fs::rename(from, to) {
        Err(error)
            if error.kind() == std::io::ErrorKind::CrossesDevices || drive(from) != drive(to) =>
        {
            copy_all(from, to)?;
            remove(from)
        }
        moved => Ok(moved?),
    }
}

fn copy_all(from: &Path, to: &Path) -> anyhow::Result<()> {
    if !from.is_dir() {
        std::fs::copy(from, to)?;
        return Ok(());
    }
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        copy_all(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}

fn remove(path: &Path) -> anyhow::Result<()> {
    if path.is_dir() {
        std::fs::remove_dir_all(path)?;
    } else {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

/// The one file `path` names, with a `*` in its last piece at most: what
/// Bardo named after the time.
fn the_one(path: &str) -> anyhow::Result<PathBuf> {
    let path = Path::new(path);
    let name = path.file_name().and_then(|name| name.to_str());
    let Some((start, end)) = name.and_then(|name| name.split_once('*')) else {
        return Ok(path.to_owned());
    };
    let mut found = Vec::new();
    for entry in std::fs::read_dir(path.parent().context("no folder")?)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.len() >= start.len() + end.len() && name.starts_with(start) && name.ends_with(end) {
            found.push(entry.path());
        }
    }
    ensure!(
        found.len() == 1,
        "{} files are {}",
        found.len(),
        path.display()
    );
    Ok(found.remove(0))
}

/// Takes everything of Bardo's out of the keychain: that of a user of
/// Windows, or of a computer, Bardo was never on.
fn forget_keys() -> anyhow::Result<()> {
    if cfg!(windows) {
        let list = Command::new("cmdkey").arg("/list").output()?;
        for line in String::from_utf8_lossy(&list.stdout).lines() {
            let Some(at) = line.find("Bardo/") else {
                continue;
            };
            let done = Command::new("cmdkey")
                .arg(format!("/delete:{}", line[at..].trim()))
                .output()?;
            ensure!(done.status.success(), "{}", line[at..].trim());
        }
        return Ok(());
    }
    let file = PathBuf::from(std::env::var_os("BARDO_QA_SECRETS").context("no keys' file")?);
    for entry in std::fs::read_dir(file.parent().context("no folder")?)? {
        let entry = entry?.path();
        if entry.is_file() && entry.file_stem() == file.file_stem() {
            std::fs::remove_file(entry)?;
        }
    }
    Ok(())
}

/// Deletes a saved key as its owner would in the keychain, Bardo not told.
fn forget_key(provider: &str, project: Option<&str>) -> anyhow::Result<()> {
    let database = bardo_storage::default_database_path()?;
    let text = |sql: &str| -> anyhow::Result<String> {
        look_at::query(&database, sql)?
            .as_str()
            .map(str::to_owned)
            .with_context(|| format!("nothing found by {sql}"))
    };
    let provider = provider.parse::<Provider>()?;
    let profile = ProfileId::from(text("SELECT id FROM user_profile")?.parse::<uuid::Uuid>()?);
    let secrets = bardo_storage::platform_secret_store()?;
    let done = match project {
        None => secrets.delete(profile, provider),
        Some(name) => {
            let name = name.replace('\'', "''");
            let id = text(&format!("SELECT id FROM project WHERE name = '{name}'"))?;
            let id = ProjectId::from(id.parse::<uuid::Uuid>()?);
            secrets.delete_project_key(profile, id, provider)
        }
    };
    done.map_err(|error| anyhow!("{error:?}"))
}

/// What fills a drive.
const FILLER: &str = "filler.bin";

/// A file of so many megabytes, no two blocks alike: a long recording, to
/// whoever copies it.
fn big_file(to: &Path, megabytes: u32) -> anyhow::Result<()> {
    use std::io::Write as _;
    let to = named(to)?;
    std::fs::create_dir_all(to.parent().context("no folder")?)?;
    let mut file = std::fs::File::create(to)?;
    let mut block: Vec<u8> = (0..1024 * 1024_u32)
        .map(|at| (at.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect();
    for at in 0..megabytes {
        block[..4].copy_from_slice(&at.to_le_bytes());
        file.write_all(&block)?;
    }
    Ok(())
}

/// Takes up all the room a drive has left but a few hundred kilobytes.
fn fill(folder: &Path) -> anyhow::Result<()> {
    use std::io::Write as _;
    ensure!(
        folder.exists(),
        "{} is not there: fill only a drive of the run's",
        folder.display()
    );
    let mut file = std::fs::File::create(folder.join(FILLER))?;
    let block = vec![0u8; 256 * 1024];
    // Bounded: the run's drives are small, and a large one is a mistake.
    for _ in 0..4 * 2048 {
        if file.write_all(&block).is_err() {
            return Ok(());
        }
    }
    bail!(
        "{} holds more than 2 GB: not a drive of the run's",
        folder.display()
    )
}

fn command(program: &str, arguments: &[&str]) -> anyhow::Result<String> {
    let done = std::process::Command::new(program)
        .args(arguments)
        .output()
        .with_context(|| format!("running {program}"))?;
    let said = String::from_utf8_lossy(&done.stdout).into_owned();
    ensure!(
        done.status.success(),
        "{program} {} failed: {said} {}",
        arguments.join(" "),
        String::from_utf8_lossy(&done.stderr)
    );
    Ok(said)
}

/// The policy with which a company keeps Edge from being driven.
fn edge_debugging(on: bool) -> anyhow::Result<()> {
    const POLICY: &str = r"HKLM\SOFTWARE\Policies\Microsoft\Edge";
    let value = if on { "1" } else { "0" };
    let name = "RemoteDebuggingAllowed";
    command(
        "reg",
        &[
            "add",
            POLICY,
            "/v",
            name,
            "/t",
            "REG_DWORD",
            "/d",
            value,
            "/f",
        ],
    )
    .map(drop)
}

/// The Recycle Bin of the system drive: its largest size in megabytes,
/// `off` (files are deleted at once) or `default`.
fn recycle_bin(size: &str) -> anyhow::Result<()> {
    let listed = command("mountvol", &["C:\\", "/L"])?;
    let volume = listed
        .split_once('{')
        .and_then(|(_, rest)| rest.split_once('}'))
        .map(|(id, _)| id)
        .context("the drive has no volume")?;
    let key = format!(
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{{{volume}}}"
    );
    if size == "default" {
        // Not there when the run never changed it.
        let _ = command("reg", &["delete", &key, "/f"]);
        return Ok(());
    }
    let (nuke, most) = match size {
        "off" => ("1", "1024"),
        most => ("0", most),
    };
    for (name, value) in [("NukeOnDelete", nuke), ("MaxCapacity", most)] {
        command(
            "reg",
            &[
                "add",
                &key,
                "/v",
                name,
                "/t",
                "REG_DWORD",
                "/d",
                value,
                "/f",
            ],
        )?;
    }
    Ok(())
}

/// A Claude Code as npm installs it: a `claude.cmd` in `folder`, in front of
/// the stand-in that writes prose.
fn claude_launcher(folder: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(folder)?;
    for entry in std::fs::read_dir(WRITES_PROSE)? {
        let entry = entry?;
        std::fs::copy(entry.path(), folder.join(entry.file_name()))?;
    }
    let (player, here) = (std::env::current_exe()?, std::path::absolute(folder)?);
    let (player, here) = (player.display(), here.display());
    let launcher = folder.join("claude.cmd");
    if cfg!(windows) {
        let text = format!("@echo off\r\n\"{player}\" stand-in \"{here}\" %*\r\n");
        return Ok(std::fs::write(launcher, text)?);
    }
    std::fs::write(
        &launcher,
        format!("#!/bin/sh\nexec \"{player}\" stand-in \"{here}\" \"$@\"\n"),
    )?;
    command("chmod", &["+x", &launcher.to_string_lossy()]).map(drop)
}

/// The newest thing in the Recycle Bin that was at `path`.
fn recycled(path: &str) -> anyhow::Result<trash::TrashItem> {
    let path = Path::new(path);
    trash::os_limited::list()
        .map_err(|error| anyhow!("reading the Recycle Bin: {error}"))?
        .into_iter()
        .filter(|item| item.original_path() == path)
        .max_by_key(|item| item.time_deleted)
        .with_context(|| format!("{} is not in the Recycle Bin", path.display()))
}

/// Where the Recycle Bin keeps it meanwhile.
fn kept_in_the_bin(item: &trash::TrashItem) -> PathBuf {
    let id = PathBuf::from(&item.id);
    if cfg!(windows) {
        return id;
    }
    // `info/<name>.trashinfo` stands beside `files/<name>`.
    let bin = id.parent().and_then(Path::parent).unwrap_or(Path::new("/"));
    bin.join("files").join(id.file_stem().unwrap_or_default())
}

/// What the Recycle Bin shows: each thing and where it was.
fn binned() -> anyhow::Result<String> {
    let mut lines: Vec<String> = (trash::os_limited::list()?.iter())
        .map(|item| format!("{}\n", item.original_path().display()))
        .collect();
    lines.sort();
    Ok(format!(
        "In the Recycle Bin: {}\n{}",
        lines.len(),
        lines.concat()
    ))
}

/// *Restore* in the Recycle Bin, of what went there last with this name: the
/// journeys before this one leave theirs.
fn restore_from_bin(name: &str) -> anyhow::Result<()> {
    let last = (trash::os_limited::list()?.into_iter())
        .filter(|item| item.name.to_string_lossy() == name)
        .max_by_key(|item| item.time_deleted)
        .with_context(|| format!("no {name} in the Recycle Bin"))?;
    Ok(trash::os_limited::restore_all([last])?)
}

/// A second drive, in a file of its own: a disk of Windows', not a folder
/// with a letter.
fn add_drive(letter: &str, megabytes: u32) -> anyhow::Result<()> {
    ensure!(
        letter.len() == 1 && letter.chars().all(|c| c.is_ascii_uppercase()),
        "a drive is one letter"
    );
    let folder = std::env::temp_dir();
    let (disk, script) = (
        folder.join(format!("qa-drive-{letter}.vhdx")),
        folder.join(format!("qa-drive-{letter}.txt")),
    );
    // One of a run before it, which stopped: this one begins with an empty one.
    if disk.exists() {
        let undo = folder.join(format!("qa-drive-{letter}-off.txt"));
        std::fs::write(
            &undo,
            format!(
                "select vdisk file=\"{}\"\r\ndetach vdisk\r\n",
                disk.display()
            ),
        )?;
        // It may stand detached already.
        command("diskpart", &["/s", &undo.to_string_lossy()]).ok();
        std::fs::remove_file(&disk)?;
    }
    std::fs::write(
        &script,
        format!(
            "create vdisk file=\"{0}\" maximum={megabytes} type=expandable\r\n\
             select vdisk file=\"{0}\"\r\nattach vdisk\r\ncreate partition primary\r\n\
             format fs=ntfs label=\"QA\" quick\r\nassign letter={letter}\r\n",
            disk.display()
        ),
    )?;
    command("diskpart", &["/s", &script.to_string_lossy()]).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_copied_whole() {
        let folder = tempfile::tempdir().unwrap();
        let (from, to) = (folder.path().join("from"), folder.path().join("to"));
        std::fs::create_dir_all(from.join("deep/er")).unwrap();
        std::fs::write(from.join("deep/er/film.txt"), "said").unwrap();
        copy_all(&from, &to).unwrap();
        assert_eq!(
            std::fs::read_to_string(to.join("deep/er/film.txt")).unwrap(),
            "said"
        );
    }

    #[test]
    fn nothing_changes_outside_a_run() {
        // The tests are no run.
        assert!(std::env::var_os("BARDO_QA_RUN").is_none());
        assert!(start_over().is_err());
        assert!(seed_release("v0.5.1", &[]).is_err());
        assert!(set("DELETE FROM job").is_err());
        assert!(machine(&["remove".into(), "x".into()]).is_err());
    }

    #[test]
    fn a_job_that_ended_says_how_long_it_took() {
        let base = tempfile::tempdir().unwrap();
        let file = base.path().join("bardo.db");
        let db = Connection::open(&file).unwrap();
        db.execute_batch("CREATE TABLE job (kind, video_title, state, created_at, updated_at)")
            .unwrap();
        assert_eq!(job_times(&file).unwrap(), "no job ended\n");
        db.execute_batch(
            "INSERT INTO job VALUES
             ('render', 'A ship', 'done', '2027-01-01T09:00:00.000Z', '2027-01-01T09:01:02.500Z'),
             ('proxies', NULL, 'done', '2027-01-01T08:00:00.000Z', '2027-01-01T08:00:01.000Z'),
             ('media', 'A ship', 'failed', '2027-01-01T08:00:00.000Z', '2027-01-01T08:00:01.000Z')",
        )
        .unwrap();
        assert_eq!(
            job_times(&file).unwrap(),
            "proxies of \"\": 1.0 s\nrender of \"A ship\": 62.5 s\n"
        );
    }

    #[test]
    fn what_was_asked_is_counted_by_request_sent() {
        let line = |method: &str, path: &str, body: Value| {
            json!({ "at_ms": 1, "outcome": "answered", "method": method, "host": "api.example",
                    "path": path, "query": {}, "headers": {}, "body": body, "body_bytes": 0 })
            .to_string()
        };
        let log = [
            line(
                "POST",
                "/v1/messages",
                json!({ "system": "You write.\nMore" }),
            ),
            line("GET", "/jobs/1", Value::Null),
            line("GET", "/jobs/1", Value::Null),
        ]
        .join("\n");
        let said = asked(&log).unwrap();
        assert_eq!(
            said,
            "Sent: 1\n1. POST api.example/v1/messages You write.\n\n\
             Only read:\nGET api.example/jobs/1, 2 times\n"
        );
    }

    #[test]
    fn a_folder_is_found_by_the_start_of_its_name_and_listed_whole() {
        let base = tempfile::tempdir().unwrap();
        let video = base.path().join("A ship-1a2b");
        std::fs::create_dir_all(video.join("Exports")).unwrap();
        let file = named(&base.path().join("A ship*").join("large.bin")).unwrap();
        assert_eq!(file, video.join("large.bin"));
        std::fs::write(file, "four").unwrap();
        let said = listed(base.path()).unwrap();
        assert!(said.contains("Exports  (folder)"), "{said}");
        assert!(said.contains("large.bin  4 bytes"), "{said}");
        assert!(named(&base.path().join("Another*")).is_err());
    }

    #[test]
    fn every_profile_is_a_backup_of_its_release() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../")
            .join(PROFILES);
        for release in ["v0.4.0", "v0.5.1", "v0.6.0", "v0.7.0", "v0.8.0", "v0.9.0"] {
            let file = std::fs::File::open(folder.join(format!("{release}.zip"))).unwrap();
            let mut archive = zip::ZipArchive::new(file).unwrap();
            assert!(archive.by_name("bardo.db").is_ok(), "{release}");
        }
    }

    #[test]
    fn the_bank_a_journey_adds_is_the_guides() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |path: &str| std::fs::read_to_string(root.join(path)).unwrap();
        let (guide, bank) = (
            read("docs/guide/en-US/media-banks.md"),
            read("e2e/qa/files/custom-bank.yaml"),
        );
        assert!(
            guide
                .replace("\r\n", "\n")
                .contains(&bank.replace("\r\n", "\n"))
        );
    }
}
