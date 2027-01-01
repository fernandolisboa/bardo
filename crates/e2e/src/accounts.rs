//! What a QA run has in place of a user's own accounts: the programs of a
//! plan (`crates/ai/standin`), a plan signed in to, and a browser that
//! comes back from a consent page. Only in a QA run, like the rest of
//! `machine`.

use std::io::{Read as _, Write as _};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use anyhow::{Context as _, anyhow, bail, ensure};
use bardo_domain::{
    PlanIdentity, PlanSession, ProfileId, Provider, SecretText, TokenGrant, TokenSet,
};

use serde_json::json;

use crate::look_at;

/// Where the stand-ins' scenarios are.
const SCENARIOS: &str = "crates/ai/tests/fixtures";

/// What a ChatGPT plan's sign-in has to have granted to be used.
const CHATGPT_SCOPES: [&str; 2] = ["resource.invoke", "chatgpt.tokens.use.direct"];

/// Puts a plan's program where its installer does, answering as each of
/// `scenarios` says, the later ones over the earlier
/// (`claude-plan/signed-in`, then `claude-plan/write-json`).
pub fn stand_in(program: &str, scenarios: &[&str]) -> anyhow::Result<()> {
    let folder = installed(program)?;
    let suffix = std::env::consts::EXE_SUFFIX;
    stand_in_at(&folder.join(format!("{program}{suffix}")), scenarios)
}

/// The same in a place of the user's own. A `.cmd` is npm's: a script that
/// starts the program beside it.
pub fn stand_in_at(to: &Path, scenarios: &[&str]) -> anyhow::Result<()> {
    let folder = to.parent().context("no folder")?;
    std::fs::create_dir_all(folder)?;
    let suffix = std::env::consts::EXE_SUFFIX;
    let from = std::env::current_exe()?.with_file_name(format!("claude-standin{suffix}"));
    let script = to.extension().is_some_and(|e| e == "cmd");
    let program = if script {
        let name = format!("claude-program{suffix}");
        // Where no `cmd` runs it (the local player), a shell does.
        if cfg!(windows) {
            std::fs::write(to, format!("@ECHO off\r\n\"%~dp0{name}\" %*\r\n"))?;
        } else {
            std::fs::copy(&from, to)?;
            std::fs::write(
                to,
                format!("#!/bin/sh\nexec \"$(dirname \"$0\")/{name}\" \"$@\"\n"),
            )?;
        }
        folder.join(name)
    } else {
        to.to_owned()
    };
    // A later scenario changes the files alone: the program may be running.
    if !program.exists() {
        std::fs::copy(&from, &program).with_context(|| format!("no {}", from.display()))?;
    }
    for old in [
        "auth-status.exit",
        "auth-status.json",
        "login-status.exit",
        "login-status.txt",
        "models.exit",
        "models.txt",
        "run.jsonl",
        "usage.exit",
        "usage.json",
        "version.txt",
    ] {
        let old = folder.join(old);
        if old.exists() {
            std::fs::remove_file(old)?;
        }
    }
    ensure!(!scenarios.is_empty(), "name what the program answers");
    for scenario in scenarios {
        let from = if scenario.contains(':')
            || scenario.starts_with('/')
            || scenario.starts_with("e2e/")
        {
            PathBuf::from(scenario)
        } else {
            Path::new(SCENARIOS).join(scenario)
        };
        let files = std::fs::read_dir(&from).with_context(|| format!("no {}", from.display()))?;
        for file in files {
            let file = file?.path();
            let to = folder.join(file.file_name().context("no name")?);
            std::fs::write(to, from_now(&std::fs::read_to_string(&file)?)?)?;
        }
    }
    Ok(())
}

/// A scenario with its days moved to the ones ahead: a limit resets in three
/// hours or tomorrow, a sign-in ends in 45 days.
fn from_now(text: &str) -> anyhow::Result<String> {
    let clock = rusqlite::Connection::open_in_memory()?;
    let at =
        |sql: &str| clock.query_row(&format!("SELECT {sql}"), [], |row| row.get::<_, String>(0));
    Ok(text
        // A limit to wait out: it resets while the journey looks.
        .replace("1797785000", &at("strftime('%s', 'now', '+45 seconds')")?)
        .replace("1797785400", &at("strftime('%s', 'now', '+3 hours')")?)
        .replace(
            "2026-12-15T08:00:00Z",
            &at("strftime('%Y-%m-%dT08:00:00Z', 'now', '+1 day')")?,
        )
        .replace(
            "2027-02-14T09:30:00.000Z",
            &at("strftime('%Y-%m-%dT09:30:00.000Z', 'now', '+45 days')")?,
        ))
}

/// Takes the program away again, as uninstalling it does.
pub fn uninstall(program: &str) -> anyhow::Result<()> {
    let folder = installed(program)?;
    if folder.exists() {
        std::fs::remove_dir_all(&folder)?;
    }
    Ok(())
}

/// The folder a plan's own installer uses.
fn installed(program: &str) -> anyhow::Result<PathBuf> {
    let home = |name: &str| std::env::var_os(name).map(PathBuf::from);
    Ok(match program {
        "claude" => home(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .context("no home")?
            .join(".local/bin"),
        "agy" if cfg!(windows) => home("LOCALAPPDATA").context("no home")?.join("agy/bin"),
        "agy" => home("HOME").context("no home")?.join(".local/bin"),
        _ => bail!("no plan runs {program}"),
    })
}

/// Where each plan's program is, and whether the path names its folder.
pub fn programs() -> anyhow::Result<String> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut out = String::new();
    for program in ["claude", "agy"] {
        let folder = installed(program)?;
        let file = folder.join(format!("{program}{}", std::env::consts::EXE_SUFFIX));
        let there = if file.exists() { "there" } else { "not there" };
        let named = std::env::split_paths(&path).any(|one| one == folder);
        let named = if named { "on PATH" } else { "not on PATH" };
        out += &format!("{}: {there}, its folder {named}\n", file.display());
    }
    Ok(out)
}

/// Signs in to a plan whose sign-in no recording can play, its access good
/// for `minutes`.
pub fn sign_in(plan: &str, minutes: u64) -> anyhow::Result<()> {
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

/// Comes back from the consent page Bardo opened in the browser, allowed by
/// `account` or (none) denied. A page that asks who signs in (ChatGPT's) gets
/// its ID token written where the run's recordings answer from: it holds this
/// sign-in's nonce, so no recording can carry it.
pub fn browser_answers(account: Option<&str>) -> anyhow::Result<()> {
    let mut page = None;
    for _ in 0..40 {
        page = opened()?
            .into_iter()
            .rev()
            .find(|page| page.contains("redirect_uri=") && page.contains("state="));
        if page.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    let page = page.context("Bardo opened no consent page")?;
    let asked = |name: &str| -> anyhow::Result<&str> {
        let (_, query) = page.split_once('?').context("no query")?;
        query
            .split('&')
            .find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))
            .with_context(|| format!("the consent page has no {name}"))
    };
    let back = decoded(asked("redirect_uri")?);
    let rest = back
        .strip_prefix("http://")
        .context("not a page of this computer's")?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let mut what = match account {
        Some(_) => "code=qa-code-0001".to_owned(),
        None => "error=access_denied".to_owned(),
    };
    if let (Some(account), Ok(nonce)) = (account, asked("nonce")) {
        let client = format!(
            "oaiapp_{}",
            account.replace(|c: char| !c.is_alphanumeric(), "")
        );
        // A later sign-in asks as the client its first one was given.
        let client = match asked("client_id")? {
            "dynamic_agent_client" => client,
            given => given.to_owned(),
        };
        what += &format!("&client_id={client}");
        identify(account, &client, &decoded(nonce))?;
    }
    let mut stream = TcpStream::connect(host).with_context(|| format!("nobody waits at {host}"))?;
    write!(
        stream,
        "GET /{path}?{what}&state={} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n",
        asked("state")?
    )?;
    let mut said = String::new();
    stream.read_to_string(&mut said)?;
    ensure!(said.starts_with("HTTP/1.1 200"), "Bardo answered {said}");
    close_browser()
}

/// Closes the browser a run opened: Windows gives its next page to one that
/// is open, whose command line then names only the first.
pub fn close_browser() -> anyhow::Result<()> {
    if cfg!(windows) {
        let _ = Command::new("taskkill")
            .args(["/F", "/IM", "msedge.exe"])
            .output()?;
    } else if let Some(file) = std::env::var_os("BARDO_QA_OPENED") {
        std::fs::write(file, "")?;
    }
    Ok(())
}

/// Where the recording of ChatGPT's token answer is, in the run's folder.
const IDENTITY: &str = "e2e/qa/cassettes/answers/plans/chatgpt-token.json";
/// The test key `chatgpt-plan/jwks.json` has the public half of.
const SIGNING_KEY: &[u8] = include_bytes!("../../ai/tests/fixtures/chatgpt-plan/signing-key.pk8");

/// Writes the answer that says who signed in.
fn identify(account: &str, client: &str, nonce: &str) -> anyhow::Result<()> {
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;

    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_secs();
    let claims = json!({
        "iss": "https://auth.openai.com", "aud": client, "sub": format!("user-{account}"),
        "email": account, "exp": now + 3600, "nonce": nonce,
    });
    let header = json!({ "alg": "RS256", "kid": "test-key-1" });
    let signed = [header, claims]
        .map(|part| URL_SAFE_NO_PAD.encode(part.to_string()))
        .join(".");
    let pair = ring::signature::RsaKeyPair::from_pkcs8(SIGNING_KEY)
        .map_err(|error| anyhow!("the test key: {error}"))?;
    let mut signature = vec![0; pair.public().modulus_len()];
    pair.sign(
        &ring::signature::RSA_PKCS1_SHA256,
        &ring::rand::SystemRandom::new(),
        signed.as_bytes(),
        &mut signature,
    )
    .map_err(|error| anyhow!("signing: {error}"))?;
    let answer = json!({
        "access_token": "qa-plan-access-0001",
        "refresh_token": "qa-plan-refresh-0001",
        "id_token": format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signature)),
        "token_type": "Bearer",
        "expires_in": 3600,
    });
    let folder = std::env::var_os("BARDO_QA_CASSETTES").context("no recordings")?;
    let file = PathBuf::from(folder).join(IDENTITY);
    ensure!(file.exists(), "the run has no recording chatgpt-sign-in");
    Ok(std::fs::write(file, answer.to_string())?)
}

/// The pages opened in the browser so far. On Windows the browser's
/// processes name them; elsewhere the local player notes each.
pub fn opened() -> anyhow::Result<Vec<String>> {
    let said = if cfg!(windows) {
        let list = "Get-CimInstance Win32_Process | ForEach-Object CommandLine";
        let done = Command::new("powershell")
            .args(["-NoProfile", "-Command", list])
            .output()?;
        String::from_utf8_lossy(&done.stdout).into_owned()
    } else {
        let Some(file) = std::env::var_os("BARDO_QA_OPENED") else {
            bail!("no list of the pages opened");
        };
        std::fs::read_to_string(file).unwrap_or_default()
    };
    Ok(said
        .split(|c: char| c.is_whitespace() || c == '"')
        .filter(|word| word.starts_with("https://") || word.starts_with("http://"))
        .map(str::to_owned)
        .collect())
}

fn decoded(text: &str) -> String {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let code = (bytes[at] == b'%')
            .then(|| text.get(at + 1..at + 3))
            .flatten()
            .and_then(|code| u8::from_str_radix(code, 16).ok());
        out.push(code.unwrap_or(bytes[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What Task Manager lists under `names`, counted by name.
pub fn running(names: &[&str]) -> anyhow::Result<String> {
    let done = if cfg!(windows) {
        Command::new("tasklist")
            .args(["/FO", "CSV", "/NH"])
            .output()?
    } else {
        Command::new("ps")
            .args(["-eo", "pid=,ppid=,args="])
            .output()?
    };
    let mut said = String::from_utf8_lossy(&done.stdout).to_lowercase();
    if !cfg!(windows) {
        said = held_by_bardo(&said);
    }
    let mut out = String::new();
    for name in names {
        let count = said
            .lines()
            .filter_map(|line| line.trim_start_matches('"').split('"').next())
            .filter(|one| one.trim().trim_end_matches(".exe") == *name)
            .count();
        out += &format!("{name}: {count} running\n");
    }
    Ok(out)
}

/// The names of the processes a Bardo still holds, of `ps`'s list. Only
/// Windows holds a run in a job object, so on the local player what a run
/// started outlives it: that does not count, nor does a program of the
/// computer itself.
fn held_by_bardo(listed: &str) -> String {
    let all: Vec<(&str, &str, &str)> = listed
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let (id, parent, program) = (words.next()?, words.next()?, words.next()?);
            Some((id, parent, program.rsplit('/').next()?))
        })
        .collect();
    let held = |parent: &str| {
        let mut parent = parent.to_owned();
        while let Some(one) = all.iter().find(|one| one.0 == parent) {
            if one.2 == "bardo" {
                return true;
            }
            parent = one.1.to_owned();
        }
        false
    };
    all.iter()
        .filter(|one| held(one.1))
        .map(|one| format!("{}\n", one.2))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_read_as_it_was() {
        assert_eq!(
            decoded("http%3A%2F%2F127.0.0.1%3A4100%2Fback"),
            "http://127.0.0.1:4100/back"
        );
        assert_eq!(decoded("100%"), "100%");
    }

    #[test]
    fn only_what_bardo_holds_is_counted() {
        let listed = " 1 0 /sbin/init\n 7 1 /x/bardo --minimized\n 8 7 /x/claude -p\n 9 8 /x/claude\n 20 1 claude\n 21 20 /x/claude\n";
        assert_eq!(held_by_bardo(listed), "claude\nclaude\n");
    }

    #[test]
    fn a_program_answers_as_its_last_scenario_says() {
        let folder = tempfile::tempdir().unwrap();
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let scenario = |name: &str| {
            let path = root.join(SCENARIOS).join(name);
            path.canonicalize().unwrap().to_string_lossy().into_owned()
        };
        let program = folder.path().join("claude");
        std::fs::write(&program, "").unwrap();
        let (checked, prose) = (
            scenario("claude-plan/signed-in"),
            scenario("claude-plan/write-prose"),
        );
        stand_in_at(&program, &[&checked, &prose]).unwrap();
        let read = |name: &str| std::fs::read_to_string(folder.path().join(name));
        assert!(read("run.jsonl").unwrap().contains("text_delta"));
        stand_in_at(&program, &[&scenario("claude-plan/not-signed-in")]).unwrap();
        assert!(read("run.jsonl").is_err());
        assert!(read("auth-status.exit").unwrap().contains('1'));
    }
}
