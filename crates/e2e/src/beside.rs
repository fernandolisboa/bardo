//! What happens around Bardo during a journey of the AI QA, while its window
//! may be open: the clock moves, the network's page is answered, a file goes,
//! another program holds a port. No Bardo opens here.

use std::io::{Read as _, Write as _};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use anyhow::{Context as _, anyhow, bail, ensure};
use serde_json::{Value, json};
use sha2::Digest as _;
use uuid::Uuid;

/// How long `hold-port` holds one that nobody frees, and `hold-files` its files.
const HELD: Duration = Duration::from_secs(120);
/// What a player lets others do with the file it plays.
#[cfg(windows)]
const FILE_SHARE_READ: u32 = 1;
/// What `free-port` says to the program that holds it.
const FREE: &str = "free";

/// Runs `args` when it is one of these commands.
pub fn run(args: &[String]) -> Option<anyhow::Result<Value>> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    Some(match args.as_slice() {
        ["clock", by] => clock(by),
        ["consent", answer] => consent(answer),
        ["hold-export", networks] => hold_export(networks),
        ["list-tokens"] => list_tokens(),
        ["list-requests", host] => list_requests(host, false),
        ["list-requests", host, "whole"] => list_requests(host, true),
        ["timezone", zone] => timezone(zone),
        ["hold-port", port] => hold_port(port),
        ["free-port", port] => free_port(port),
        ["holding-port", port] => holding_port(port),
        ["delete-files", pattern] => change_files(pattern, None),
        ["rename-files", pattern, suffix] => change_files(pattern, Some(suffix)),
        ["copy-file", pattern, to] => copy_file(pattern, Path::new(to)),
        ["grow-files", pattern, megabytes] => grow_files(pattern, megabytes),
        ["long-copy", pattern, times] => long_copy(pattern, times),
        ["slow-start", pattern] => slow_start(pattern),
        ["slow-speech", pattern] => slow_speech(pattern),
        ["hold-files", pattern] => hold_files(pattern),
        ["holding-file", file] => holding_file(Path::new(file)),
        _ => return None,
    })
}

/// Moves Bardo's clock: `+3d2h` from where it is, or to a time of this
/// computer's zone, `2027-11-07T00:30`. Never back: what was written since
/// would be in the future.
fn clock(by: &str) -> anyhow::Result<Value> {
    let (real, now) = (SystemTime::now(), bardo_domain::now());
    let wanted = match by.strip_prefix('+') {
        Some(span) => now + length(span)?,
        None => {
            let at: jiff::civil::DateTime = by.parse().with_context(|| format!("no time: {by}"))?;
            at.to_zoned(jiff::tz::TimeZone::system())?
                .timestamp()
                .into()
        }
    };
    ensure!(wanted > now, "{by} is not ahead of Bardo's clock");
    bardo_replay::move_clock(wanted.duration_since(real)?)?;
    let zoned = jiff::Timestamp::try_from(wanted)?.to_zoned(jiff::tz::TimeZone::system());
    Ok(json!({ "now": zoned.to_string() }))
}

/// `1d4h30m`.
fn length(span: &str) -> anyhow::Result<Duration> {
    let (mut total, mut digits) = (0, String::new());
    for letter in span.chars() {
        if letter.is_ascii_digit() {
            digits.push(letter);
            continue;
        }
        let unit = match letter {
            'd' => 86_400,
            'h' => 3_600,
            'm' => 60,
            's' => 1,
            _ => bail!("no length of time: {span}"),
        };
        total += unit * digits.parse::<u64>().with_context(|| span.to_owned())?;
        digits.clear();
    }
    ensure!(total > 0 && digits.is_empty(), "no length of time: {span}");
    Ok(Duration::from_secs(total))
}

/// Answers the page of the sign-in Bardo waits for, as the browser would
/// after the user's choice: `allow`, `deny`, or `error:<code>` for another
/// refusal of the network's.
fn consent(answer: &str) -> anyhow::Result<Value> {
    let folder = std::env::var_os(bardo_replay::FOLDER_VARIABLE).context("no run's folder")?;
    let page = std::fs::read_to_string(Path::new(&folder).join("consent.txt"))
        .context("no sign-in has begun")?;
    let query = page.split_once('?').context("the page has no query")?.1;
    let asked = |name: &str| {
        form_urlencoded::parse(query.as_bytes())
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
            .ok_or_else(|| anyhow!("the page has no {name}"))
    };
    let (to, state) = (asked("redirect_uri")?, asked("state")?);
    let rest = to
        .strip_prefix("http://")
        .context("not a loopback address")?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let said = match answer {
        "allow" => "code=qa-code".to_owned(),
        "deny" => "error=access_denied".to_owned(),
        other => match other.strip_prefix("error:") {
            Some(code) => format!("error={code}"),
            None => bail!("a page is answered with allow, deny or error:<code>"),
        },
    };
    let state: String = form_urlencoded::byte_serialize(state.as_bytes()).collect();
    let Ok(mut stream) = TcpStream::connect(host) else {
        // What a browser shows when Bardo no longer waits.
        return Ok(json!({ "page": "nobody answers" }));
    };
    write!(
        stream,
        "GET /{path}?{said}&state={state} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    )?;
    let mut page = String::new();
    stream.read_to_string(&mut page)?;
    // What the user's browser would show, for a journey that keeps it.
    std::fs::write(
        beside_the_log("sign-in-page.html")?,
        page.split_once("\r\n\r\n").map_or("", |(_, body)| body),
    )?;
    Ok(json!({ "page": page.lines().next().unwrap_or_default() }))
}

/// Has the next export wait once it wrote so many networks, as on a slow
/// disk, until someone cancels it or two minutes go by.
fn hold_export(networks: &str) -> anyhow::Result<Value> {
    let after: usize = networks.parse().context("after how many networks")?;
    let folder = std::env::var_os(bardo_replay::FOLDER_VARIABLE).context("no run's folder")?;
    std::fs::write(
        Path::new(&folder).join("hold-export.txt"),
        after.to_string(),
    )?;
    Ok(json!({ "waits_after": after }))
}

fn beside_the_log(name: &str) -> anyhow::Result<PathBuf> {
    let log = bardo_app::logging::default_log_path().context("no folder for the logs")?;
    Ok(log.with_file_name(name))
}

/// Every request a host got so far and what it answered, in
/// `{logs}/requests.txt`: its place, the bytes of a file it carried, and the
/// first line of the answer; `whole` adds what each one said.
fn list_requests(host: &str, whole: bool) -> anyhow::Result<Value> {
    let folder = std::env::var_os(bardo_replay::FOLDER_VARIABLE).context("no run's folder")?;
    let folder = Path::new(&folder);
    let cassettes = bardo_replay::Cassettes::read(&folder.join("cassettes.toml"))?;
    let log = std::fs::read_to_string(folder.join(bardo_replay::LOG))?;
    let entries = (log.lines())
        .filter_map(|line| serde_json::from_str::<bardo_replay::Entry>(line).ok())
        .filter(|entry| bardo_replay::fits(host, &entry.host, false));
    let mut lines = Vec::new();
    for entry in entries {
        let answer = (entry.played.as_ref())
            .and_then(|played| {
                let held = &cassettes.cassette;
                let cassette = held.iter().find(|one| one.id == played.cassette)?;
                cassette.step.get(played.step)?.answer.as_deref()
            })
            .map(|answer| first_line(&folder.join(answer)))
            .transpose()?
            .unwrap_or_else(|| "no answer".to_owned());
        let bytes = (entry.headers.get("content-range").and_then(Value::as_str))
            .map(|range| format!(" ({range})"))
            .unwrap_or_default();
        let at = jiff::Timestamp::from_millisecond(entry.at_ms.try_into()?)?;
        lines.push(format!(
            "{at:.0} {} {}{}{bytes}: {answer}",
            entry.method, entry.host, entry.path
        ));
        if whole && !entry.body.is_null() {
            // A text in it reads as one, line by line.
            let said = serde_json::to_string_pretty(&entry.body)?;
            lines.push(said.replace("\\n", "\n") + "\n");
        }
    }
    std::fs::write(beside_the_log("requests.txt")?, lines.join("\n") + "\n")?;
    Ok(json!({ "requests": lines }))
}

/// The status a recorded answer begins with; one that is only a body is a
/// plain 200.
fn first_line(answer: &Path) -> anyhow::Result<String> {
    if answer.extension().is_none_or(|kind| kind != "http") {
        return Ok("200".into());
    }
    let bytes = std::fs::read(answer).with_context(|| answer.display().to_string())?;
    let line = bytes.split(|byte| *byte == b'\n').next().unwrap_or(&[]);
    let line = String::from_utf8_lossy(line);
    let status = line.split_once(' ').map_or(&*line, |(_, status)| status);
    Ok(status.trim().to_owned())
}

/// What the vault holds for each account, in `{logs}/tokens.txt`: nothing,
/// or a short fingerprint of each token, which tells a new one from the old
/// without showing either, and when its access was last renewed and ends.
fn list_tokens() -> anyhow::Result<Value> {
    let database = bardo_storage::default_database_path()?;
    let accounts = crate::look_at::query(
        &database,
        "SELECT json_group_array(json_array(profile_id, id, network, handle, coalesce( \
         'renewed ' || coalesce(strftime('%Y-%m-%d %H:%M', refreshed_at / 1000, 'unixepoch'), 'never') \
         || ', ends ' || strftime('%Y-%m-%d %H:%M', expires_at / 1000, 'unixepoch') || ' UTC', ''))) \
         FROM (SELECT network_account.*, refreshed_at, expires_at FROM network_account \
         LEFT JOIN network_connection ON account_id = id ORDER BY network, handle)",
    )?;
    let accounts: Vec<[String; 5]> =
        serde_json::from_str(accounts.as_str().context("no accounts")?)?;
    let secrets = bardo_storage::platform_connection_secrets()?;
    let mut lines = Vec::new();
    for [owner, account, network, handle, access] in accounts {
        let tokens = secrets
            .tokens(
                owner.parse::<Uuid>()?.into(),
                account.parse::<Uuid>()?.into(),
            )
            .map_err(|error| anyhow!("reading the vault: {error:?}"))?;
        lines.push(match tokens {
            None => format!("{network} {handle}: no tokens"),
            Some(tokens) => format!(
                "{network} {handle}: access token {}, refresh token {}, {access}",
                fingerprint(tokens.access_token()),
                tokens
                    .refresh_token()
                    .map_or("none".to_owned(), fingerprint)
            ),
        });
    }
    std::fs::write(beside_the_log("tokens.txt")?, lines.join("\n") + "\n")?;
    Ok(json!({ "accounts": lines }))
}

fn fingerprint(token: &str) -> String {
    let digest = sha2::Sha256::digest(token.as_bytes());
    digest[..3]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The computer's time zone, by its IANA name.
fn timezone(zone: &str) -> anyhow::Result<Value> {
    if cfg!(windows) {
        let name = match zone {
            "America/Sao_Paulo" => "E. South America Standard Time",
            "America/New_York" => "Eastern Standard Time",
            "UTC" => "UTC",
            _ => bail!("say what Windows calls {zone}"),
        };
        let done = Command::new("tzutil").args(["/s", name]).status()?;
        ensure!(done.success(), "tzutil ended with {done}");
    } else {
        let file = Path::new("/usr/share/zoneinfo").join(zone);
        ensure!(file.is_file(), "this computer does not know {zone}");
        let link = Path::new("/etc/localtime");
        let _ = std::fs::remove_file(link);
        #[cfg(unix)]
        std::os::unix::fs::symlink(file, link)?;
    }
    Ok(json!({ "zone": zone }))
}

/// Another program on `port` of this computer, for a while.
fn hold_port(port: &str) -> anyhow::Result<Value> {
    Command::new(std::env::current_exe()?)
        .args(["holding-port", port])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    for _ in 0..50 {
        if TcpStream::connect((Ipv4Addr::LOCALHOST, port.parse()?)).is_ok() {
            return Ok(json!({ "held": port }));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    bail!("port {port} was not taken")
}

fn holding_port(port: &str) -> anyhow::Result<Value> {
    let held = TcpListener::bind((Ipv4Addr::LOCALHOST, port.parse()?))?;
    let (sender, freed) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for caller in held.incoming().flatten() {
            let mut said = String::new();
            let _ = { caller }.read_to_string(&mut said);
            if said == FREE {
                let _ = sender.send(());
            }
        }
    });
    let _ = freed.recv_timeout(HELD);
    Ok(json!({ "held": port }))
}

/// The program on `port` closes.
fn free_port(port: &str) -> anyhow::Result<Value> {
    let at = (Ipv4Addr::LOCALHOST, port.parse()?);
    TcpStream::connect(at)?.write_all(FREE.as_bytes())?;
    for _ in 0..50 {
        if TcpListener::bind(at).is_ok() {
            return Ok(json!({ "free": port }));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    bail!("port {port} is still held")
}

/// Deletes the files `pattern` names, or gives each `suffix` at its end, as
/// a user in Explorer: `*` in the last piece, `**/` before it.
fn change_files(pattern: &str, suffix: Option<&str>) -> anyhow::Result<Value> {
    let found = files(pattern)?;
    for file in &found {
        match suffix {
            None => std::fs::remove_file(file)?,
            Some(suffix) => std::fs::rename(file, beside(file, suffix))?,
        }
    }
    Ok(json!({ "files": found }))
}

/// The one file `pattern` names, by a path a journey knows, as `choose_file`
/// needs.
fn copy_file(pattern: &str, to: &Path) -> anyhow::Result<Value> {
    let found = files(pattern)?;
    ensure!(found.len() == 1, "{pattern} names {} files", found.len());
    std::fs::copy(&found[0], to)?;
    Ok(json!({ "file": to }))
}

/// A video of `megabytes` more, as a long render would be: an empty box at
/// its end, which players skip.
fn grow_files(pattern: &str, megabytes: &str) -> anyhow::Result<Value> {
    let size = megabytes.parse::<u32>()? * 1024 * 1024;
    let found = files(pattern)?;
    for file in &found {
        let mut file = std::fs::OpenOptions::new().append(true).open(file)?;
        file.write_all(&size.to_be_bytes())?;
        file.write_all(b"free")?;
        file.write_all(&vec![0; size as usize - 8])?;
    }
    Ok(json!({ "files": found }))
}

/// Opens the files `pattern` names as a player does: others may read them,
/// and on Windows nobody can write or delete them meanwhile.
fn hold_files(pattern: &str) -> anyhow::Result<Value> {
    let found = files(pattern)?;
    for file in &found {
        let mut holder = Command::new(std::env::current_exe()?)
            .arg("holding-file")
            .arg(file)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut said = [0; 4];
        let out = holder.stdout.as_mut().context("the holder's output")?;
        out.read_exact(&mut said)
            .with_context(|| format!("{} was not opened", file.display()))?;
    }
    Ok(json!({ "held": found }))
}

fn holding_file(file: &Path) -> anyhow::Result<Value> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, FILE_SHARE_READ);
    let _held = options.open(file)?;
    let mut out = std::io::stdout();
    out.write_all(b"held")?;
    out.flush()?;
    std::thread::sleep(HELD);
    Ok(json!({ "held": file }))
}

/// A copy of each video `pattern` names, ending in `.long.mp4` and played
/// `times` over: one longer than a network takes.
fn long_copy(pattern: &str, times: &str) -> anyhow::Result<Value> {
    let again = times
        .parse::<u32>()?
        .checked_sub(1)
        .context("no times over")?;
    let found = files(pattern)?;
    for file in &found {
        ffmpeg(
            &["-stream_loop", &again.to_string()],
            file,
            &["-c", "copy"],
            &beside(file, ".long.mp4"),
        )?;
    }
    Ok(json!({ "files": found }))
}

/// A video as another program would save it: its index at the end.
fn slow_start(pattern: &str) -> anyhow::Result<Value> {
    remake(pattern, ".mp4", &["-c", "copy"])
}

/// A narration said twice as slowly, for a video as long as its chapters
/// need: what the database keeps of it is the journey's to write.
fn slow_speech(pattern: &str) -> anyhow::Result<Value> {
    remake(pattern, ".mp3", &["-af", "atempo=0.5"])
}

/// Passes each file `pattern` names through ffmpeg, with these arguments.
fn remake(pattern: &str, suffix: &str, how: &[&str]) -> anyhow::Result<Value> {
    let found = files(pattern)?;
    for file in &found {
        let to = beside(file, suffix);
        ffmpeg(&[], file, how, &to)?;
        std::fs::rename(to, file)?;
    }
    Ok(json!({ "files": found }))
}

/// Runs the bundled ffmpeg from `file` to `to`.
fn ffmpeg(reading: &[&str], file: &Path, how: &[&str], to: &Path) -> anyhow::Result<()> {
    let ffmpeg = bardo_media::ffmpeg::Ffmpeg::locate()
        .map_err(|error| anyhow!("the bundled ffmpeg: {error:?}"))?;
    let done = Command::new(ffmpeg.ffmpeg_path())
        .args(["-v", "error", "-y"])
        .args(reading)
        .arg("-i")
        .arg(file)
        .args(how)
        .arg(to)
        .status()?;
    ensure!(done.success(), "ffmpeg ended with {done}");
    Ok(())
}

fn beside(file: &Path, suffix: &str) -> PathBuf {
    let mut to = file.to_path_buf().into_os_string();
    to.push(suffix);
    to.into()
}

/// The files `pattern` names.
fn files(pattern: &str) -> anyhow::Result<Vec<PathBuf>> {
    let path = Path::new(pattern);
    let name = path.file_name().context("no file named")?.to_string_lossy();
    let mut folder = path.parent().context("no folder named")?;
    let deep = folder.file_name().is_some_and(|last| last == "**");
    if deep {
        folder = folder.parent().context("no folder named")?;
    }
    let mut found = Vec::new();
    look(folder, &name, deep, &mut found)?;
    ensure!(!found.is_empty(), "no file {pattern}");
    Ok(found)
}

fn look(folder: &Path, name: &str, deep: bool, found: &mut Vec<PathBuf>) -> anyhow::Result<()> {
    for entry in std::fs::read_dir(folder).with_context(|| folder.display().to_string())? {
        let entry = entry?.path();
        if entry.is_dir() {
            if deep {
                look(&entry, name, deep, found)?;
            }
        } else if let Some(file) = entry.file_name()
            && fits(&file.to_string_lossy(), name)
        {
            found.push(entry);
        }
    }
    Ok(())
}

fn fits(file: &str, name: &str) -> bool {
    match name.split_once('*') {
        Some((start, end)) => {
            file.len() >= start.len() + end.len() && file.starts_with(start) && file.ends_with(end)
        }
        None => file == name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_of_time_is_read_or_refused() {
        assert_eq!(length("1d4h30m").unwrap(), Duration::from_secs(102_600));
        for wrong in ["", "3", "d", "3w"] {
            assert!(length(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_pattern_names_files_by_their_ends() {
        assert!(fits("render-1.mp4", "render-*.mp4") && fits("a.txt", "a.txt"));
        assert!(!fits("render.mp4", "render-*.mp4") && !fits("b.txt", "a.txt"));
    }
}
