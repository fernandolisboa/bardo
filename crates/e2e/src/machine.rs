//! What a QA run does to the computer around Bardo, on a throwaway machine
//! only: the data of an older release put in place as it left it, a Bardo
//! that starts over, a key deleted by hand, a policy of Edge's, a drive
//! that fills, the Recycle Bin's size. Without `BARDO_QA_RUN`, which only the
//! runner and the local player set, none of it does anything.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{Context as _, anyhow, bail, ensure};
use bardo_domain::{
    PlanIdentity, PlanSession, ProfileId, ProjectId, Provider, SecretText, TokenGrant, TokenSet,
};
use bardo_storage::DataPaths;
use rusqlite::Connection;
use serde_json::{Value, json};

use crate::look_at;

/// Where the data of older releases is: backups each made of its own
/// showcase (`e2e/qa/profiles/README.md`).
const PROFILES: &str = "e2e/qa/profiles";

/// What the stand-in of Claude Code answers from, behind a `claude.cmd`.
const WRITES_PROSE: &str = "crates/ai/tests/fixtures/claude-plan/write-prose";

/// What a ChatGPT plan's sign-in has to have granted to be used.
const CHATGPT_SCOPES: [&str; 2] = ["resource.invoke", "chatgpt.tokens.use.direct"];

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

/// What may be done while Bardo is open, for it never opens its data.
pub fn machine(what: &[String]) -> anyhow::Result<Value> {
    in_a_run()?;
    let words: Vec<&str> = what.iter().map(String::as_str).collect();
    match words[..] {
        ["forget-key", provider] => forget_key(provider, None)?,
        ["forget-key", provider, project] => forget_key(provider, Some(project))?,
        ["edge-debugging", on @ ("on" | "off")] => edge_debugging(on == "on")?,
        ["recycle-bin", size] => recycle_bin(size)?,
        ["recycled", to, path] => write(to, &contents(&kept_in_the_bin(&recycled(path)?))?)?,
        ["sign-in", plan, minutes] => sign_in(plan, minutes.parse()?)?,
        ["claude-launcher", folder] => claude_launcher(Path::new(folder))?,
        ["drive", "add", letter, megabytes] => add_drive(letter, megabytes.parse()?)?,
        ["drive", "fill", folder] => fill(Path::new(folder))?,
        ["drive", "empty", folder] => std::fs::remove_file(Path::new(folder).join(FILLER))?,
        ["keys", to] => write(to, &keychain()?)?,
        ["rows", to, sql] => {
            let database = bardo_storage::default_database_path()?;
            write(to, &look_at::rows(&database, sql)?)?;
        }
        ["look-in", to, path] => write(to, &contents(Path::new(path))?)?,
        ["list", to, path] => write(to, &listed(Path::new(path))?)?,
        ["search", to, text, ref places @ ..] if !places.is_empty() => {
            write(to, &searched(text, places)?)?;
        }
        ["move", from, to] => {
            std::fs::rename(from, to).with_context(|| format!("moving {from} to {to}"))?
        }
        ["remove", path] => remove(Path::new(path))?,
        ["copy", from, to] => {
            std::fs::create_dir_all(Path::new(to).parent().context("no folder")?)?;
            std::fs::copy(from, to).with_context(|| format!("copying {from} to {to}"))?;
        }
        ["write", to, text] => write(to, text)?,
        ["bin-list", to] => write(to, &binned()?)?,
        ["bin-restore", name] => restore_from_bin(name)?,
        ["big-file", to, megabytes] => {
            let to = named(Path::new(to))?;
            std::fs::create_dir_all(to.parent().context("no folder")?)?;
            std::fs::File::create(to)?.set_len(megabytes.parse::<u64>()? << 20)?;
        }
        _ => bail!("no such change: machine {}", words.join(" ")),
    }
    Ok(json!({ "done": words.join(" ") }))
}

fn write(to: &str, text: &str) -> anyhow::Result<()> {
    std::fs::create_dir_all(Path::new(to).parent().context("no folder")?)?;
    Ok(std::fs::write(to, text)?)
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

fn remove(path: &Path) -> anyhow::Result<()> {
    if path.is_dir() {
        std::fs::remove_dir_all(path)?;
    } else {
        std::fs::remove_file(path)?;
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

/// Signs in to a plan whose sign-in no recording can play, its access good
/// for `minutes`.
fn sign_in(plan: &str, minutes: u64) -> anyhow::Result<()> {
    let provider = plan.parse::<Provider>()?;
    let database = bardo_storage::default_database_path()?;
    let owner = look_at::query(&database, "SELECT id FROM user_profile")?;
    let owner = owner
        .as_str()
        .context("no profile")?
        .parse::<uuid::Uuid>()?;
    let owner = ProfileId::from(owner);
    let tokens = TokenSet::granted(
        &TokenGrant {
            access_token: SecretText::new("qa-plan-access-0001"),
            refresh_token: Some(SecretText::new("qa-plan-refresh-0001")),
            expires_in: Duration::from_secs(minutes * 60),
            scopes: Vec::new(),
        },
        SystemTime::now(),
    );
    let mut session = PlanSession::new("qa-plan-client", tokens).context("no session")?;
    let secrets = bardo_storage::platform_connection_secrets()?;
    if provider == Provider::ChatGptPlan {
        let who = PlanIdentity {
            subject: "user-qa-0001".into(),
            name: "user@example.com".into(),
        };
        let scopes = CHATGPT_SCOPES.map(str::to_owned).to_vec();
        session = session
            .with_sign_in(who, scopes, None)
            .context("no identity")?;
        secrets
            .set_plan_host_id(provider, "bardo-0a1b2c3d-0000-4000-8000-000000000538")
            .map_err(|error| anyhow!("{error:?}"))?;
    }
    secrets
        .set_plan_session(owner, provider, &session)
        .map_err(|error| anyhow!("{error:?}"))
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

/// *Restore* in the Recycle Bin, of what has this name there.
fn restore_from_bin(name: &str) -> anyhow::Result<()> {
    let items: Vec<_> = (trash::os_limited::list()?.into_iter())
        .filter(|item| item.name.to_string_lossy() == name)
        .collect();
    ensure!(
        items.len() == 1,
        "{} of {name} in the Recycle Bin",
        items.len()
    );
    Ok(trash::os_limited::restore_all(items)?)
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
    ensure!(!disk.exists(), "{letter}: is there already");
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
    fn nothing_changes_outside_a_run() {
        // The tests are no run.
        assert!(std::env::var_os("BARDO_QA_RUN").is_none());
        assert!(start_over().is_err());
        assert!(seed_release("v0.5.1", &[]).is_err());
        assert!(set("DELETE FROM job").is_err());
        assert!(machine(&["remove".into(), "x".into()]).is_err());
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
        for release in ["v0.4.0", "v0.5.1", "v0.9.0"] {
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
