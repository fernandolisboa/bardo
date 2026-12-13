//! The user's own Claude Code (ADR-0060, `docs/spec/claude-plan.md`):
//! finding it, asking its version and sign-in, and the isolated plan run
//! every later use of the Claude plan goes through.
//!
//! Bardo runs the unmodified program the user installed and signed in
//! to, as the user would in a terminal. It never reads, copies or keeps a
//! Claude credential. A plan run:
//!
//! - starts with no window, inside a Windows Job Object that kills every
//!   process of the run when the run ends or Bardo goes away (a
//!   `claude.cmd` launcher's child included);
//! - runs from an empty folder of its own under the data home, with the
//!   instructions in a file beside that folder, never on the command line;
//! - gets the environment it inherits minus every variable that outranks
//!   the plan's sign-in or sends requests elsewhere;
//! - turns off the user's customizations (safe mode, no MCP servers, no
//!   commands or skills, no auto memory, no session kept) and every
//!   built-in tool;
//! - is ended before its request is written unless its `system/init`
//!   event says the plan pays (`apiKeySource: none`).

use std::ffi::{OsStr, OsString};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant, SystemTime};

use bardo_domain::{
    ClaudeAuth, ClaudeCode, ClaudeCodeFailure, ClaudeCodeFailureKind, ClaudeCodeVersion,
    ClaudeSignIn,
};
use serde_json::Value;

use crate::claude;

/// The names Claude Code is installed under, in the order they are
/// looked for in each place. The native installer puts `claude.exe`; an
/// npm install a `claude.cmd` launcher.
#[cfg(windows)]
pub const PROGRAM_NAMES: &[&str] = &["claude.exe", "claude.cmd"];
#[cfg(not(windows))]
pub const PROGRAM_NAMES: &[&str] = &["claude"];

/// The variables a plan run never inherits: each outranks the plan's
/// sign-in or sends the requests somewhere else. Bare mode
/// (`CLAUDE_CODE_SIMPLE`) ignores the plan's sign-in altogether. Every
/// `CLAUDE_CODE_USE_*` provider switch is dropped too.
pub const DROPPED_VARIABLES: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "ANTHROPIC_PROFILE",
    "ANTHROPIC_FEDERATION_RULE_ID",
    "ANTHROPIC_ORGANIZATION_ID",
    "CLAUDE_CODE_SIMPLE",
];

/// The prefix of the switches that send Claude Code to a cloud provider
/// (`CLAUDE_CODE_USE_BEDROCK`, `_VERTEX`, `_FOUNDRY` and any later one).
pub const DROPPED_PREFIX: &str = "CLAUDE_CODE_USE_";

/// How long `claude --version` or `claude auth status` may take.
pub const ASK_TIMEOUT: Duration = Duration::from_secs(30);

/// How long a plan run may take to say how it would bill (`system/init`)
/// before Bardo gives up on it, having written nothing.
pub const START_TIMEOUT: Duration = Duration::from_secs(60);

/// How long the tiny run of the check may take as a whole.
pub const TINY_RUN_TIMEOUT: Duration = Duration::from_secs(120);

/// What the tiny run asks: one word back, nothing else.
pub const TINY_PROMPT: &str = "Reply with the single word OK.";

/// The instructions of the tiny run, in place of Claude Code's own.
pub const TINY_INSTRUCTIONS: &str = "You answer with exactly one word.";

/// Looks for Claude Code on `PATH` (each name in [`PROGRAM_NAMES`] in
/// every folder of it, in order) and then in the native installer's
/// folder, `<home>\.local\bin`. Each file is listed once.
pub fn find_installations(path: Option<&OsStr>, home: Option<&Path>) -> Vec<PathBuf> {
    let folders: Vec<PathBuf> = path
        .map(|path| std::env::split_paths(path).collect())
        .unwrap_or_default();
    let mut found: Vec<PathBuf> = Vec::new();
    let mut add = |candidate: PathBuf| {
        if candidate.is_file() && !found.iter().any(|known| same_file(known, &candidate)) {
            found.push(candidate);
        }
    };
    for name in PROGRAM_NAMES {
        for folder in folders
            .iter()
            .filter(|folder| !folder.as_os_str().is_empty())
        {
            add(folder.join(name));
        }
    }
    if let Some(home) = home {
        let native = home.join(".local").join("bin");
        for name in PROGRAM_NAMES {
            add(native.join(name));
        }
    }
    found
}

/// Two paths to one file: the same file once resolved, or the same text
/// (Windows compares paths without case).
fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => {
            a.as_os_str().to_string_lossy().to_lowercase()
                == b.as_os_str().to_string_lossy().to_lowercase()
        }
    }
}

/// The environment of a plan run: the one given, minus
/// [`DROPPED_VARIABLES`] and the `CLAUDE_CODE_USE_*` switches (names
/// compared without case, as Windows does), plus auto memory turned off.
/// `CLAUDE_CONFIG_DIR` stays, so Claude Code finds the user's sign-in.
pub fn plan_environment(
    inherited: impl IntoIterator<Item = (OsString, OsString)>,
) -> Vec<(OsString, OsString)> {
    let mut kept: Vec<(OsString, OsString)> = inherited
        .into_iter()
        .filter(|(name, _)| {
            let name = name.to_string_lossy().to_ascii_uppercase();
            !DROPPED_VARIABLES.contains(&name.as_str())
                && !name.starts_with(DROPPED_PREFIX)
                && name != "CLAUDE_CODE_DISABLE_AUTO_MEMORY"
        })
        .collect();
    kept.push((
        OsString::from("CLAUDE_CODE_DISABLE_AUTO_MEMORY"),
        OsString::from("1"),
    ));
    kept
}

/// What one plan run asks of Claude Code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanRunSettings {
    pub model: &'static str,
    pub effort: &'static str,
    pub max_turns: u32,
    pub max_output_tokens: u32,
}

impl PlanRunSettings {
    /// The tiny run of the check: the quick model at the lowest effort.
    pub fn tiny() -> Self {
        Self {
            model: claude::QUICK_MODEL,
            effort: claude::LOWEST_EFFORT,
            max_turns: 1,
            max_output_tokens: claude::LOWEST_MAX_TOKENS,
        }
    }
}

/// The arguments of a plan run, in order. Nothing the user wrote is among
/// them: the request goes on standard input, the instructions in
/// `instructions`.
pub fn plan_arguments(settings: &PlanRunSettings, instructions: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
    ]
    .into_iter()
    .map(OsString::from)
    .collect();
    args.push("--system-prompt-file".into());
    args.push(instructions.as_os_str().to_owned());
    for (flag, value) in [
        ("--model", settings.model.to_owned()),
        ("--effort", settings.effort.to_owned()),
        ("--tools", String::new()),
        ("--permission-mode", "dontAsk".to_owned()),
        ("--permission-prompts", "none".to_owned()),
        ("--max-turns", settings.max_turns.to_string()),
    ] {
        args.push(flag.into());
        args.push(value.into());
    }
    for flag in [
        "--safe-mode",
        "--strict-mcp-config",
        "--disable-slash-commands",
        "--no-session-persistence",
    ] {
        args.push(flag.into());
    }
    args
}

/// One user message on standard input, as `--input-format stream-json`
/// takes it.
pub fn user_message(text: &str) -> String {
    serde_json::json!({
        "type": "user",
        "message": {
            "role": "user",
            "content": [{ "type": "text", "text": text }],
        },
        "parent_tool_use_id": null,
    })
    .to_string()
}

/// A started Claude Code and the Job Object holding it. Dropping it (or
/// [`Running::end`]) ends every process of the run.
pub struct Running {
    child: Child,
    #[cfg(windows)]
    _job: Option<win32job::Job>,
}

impl Running {
    /// Starts `program` with `args`, the plan run's environment, no
    /// window, all three streams piped, from `folder`.
    pub fn start(
        program: &Path,
        args: &[OsString],
        folder: &Path,
    ) -> Result<Running, ClaudeCodeFailure> {
        if !program.is_file() {
            return Err(ClaudeCodeFailure::new(
                ClaudeCodeFailureKind::Missing,
                program.display().to_string(),
            ));
        }
        let mut command = Command::new(program);
        command
            .args(args)
            .current_dir(folder)
            .env_clear()
            .envs(plan_environment(std::env::vars_os()))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let child = command.spawn().map_err(|error| {
            let kind = if error.kind() == std::io::ErrorKind::NotFound {
                ClaudeCodeFailureKind::Missing
            } else {
                ClaudeCodeFailureKind::Unreachable
            };
            ClaudeCodeFailure::new(kind, error.to_string())
        })?;
        #[cfg(windows)]
        {
            // Assigned right after the start: a process the run starts
            // from then on belongs to the job too. Without a job nothing
            // could end what the run starts, so it does not go on.
            let mut child = child;
            match kill_on_close_job(&child) {
                Some(job) => Ok(Running {
                    child,
                    _job: Some(job),
                }),
                None => {
                    let _ = child.kill();
                    let _ = child.wait();
                    Err(ClaudeCodeFailure::new(
                        ClaudeCodeFailureKind::Unreachable,
                        "no job object for the run",
                    ))
                }
            }
        }
        #[cfg(not(windows))]
        Ok(Running { child })
    }

    pub fn stdin(&mut self) -> Option<ChildStdin> {
        self.child.stdin.take()
    }

    /// Hands standard output over line by line, on a thread of its own,
    /// and standard error whole once the run ends.
    pub fn output(&mut self) -> (Receiver<String>, Receiver<String>) {
        let (lines, lines_out) = channel();
        if let Some(stdout) = self.child.stdout.take() {
            std::thread::spawn(move || {
                for line in BufReader::new(stdout).lines() {
                    let Ok(line) = line else { break };
                    if lines.send(line).is_err() {
                        break;
                    }
                }
            });
        }
        let (errors, errors_out) = channel();
        if let Some(mut stderr) = self.child.stderr.take() {
            std::thread::spawn(move || {
                let mut text = String::new();
                let _ = stderr.read_to_string(&mut text);
                let _ = errors.send(text);
            });
        }
        (lines_out, errors_out)
    }

    /// Waits for the run to end by itself, up to `limit`.
    pub fn wait(&mut self, limit: Duration) -> Option<std::process::ExitStatus> {
        let until = Instant::now() + limit;
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => return Some(status),
                Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
                _ => return None,
            }
        }
    }

    /// The process id of the program started.
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// Ends the run: every process of its job, then its own.
    pub fn end(self) {}
}

impl Drop for Running {
    fn drop(&mut self) {
        // The job, dropped after this, kills what the program started.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(windows)]
fn kill_on_close_job(child: &Child) -> Option<win32job::Job> {
    use std::os::windows::io::AsRawHandle;
    let mut info = win32job::ExtendedLimitInfo::new();
    info.limit_kill_on_job_close();
    let job = win32job::Job::create_with_limit_info(&info).ok()?;
    job.assign_process(child.as_raw_handle() as isize).ok()?;
    Some(job)
}

/// Runs `program` with `args` and no input, and gives what it printed
/// once it ends, or fails when it takes longer than `limit`.
fn ask(
    program: &Path,
    args: &[&str],
    folder: &Path,
    limit: Duration,
) -> Result<(Option<i32>, String), ClaudeCodeFailure> {
    let args: Vec<OsString> = args.iter().map(OsString::from).collect();
    let mut running = Running::start(program, &args, folder)?;
    drop(running.stdin());
    let (lines, _errors) = running.output();
    let Some(status) = running.wait(limit) else {
        return Err(ClaudeCodeFailure::new(
            ClaudeCodeFailureKind::Unreachable,
            "no answer in time",
        ));
    };
    // The reader ends with standard output; give it a moment to hand the
    // last lines over.
    let mut text = String::new();
    let until = Instant::now() + Duration::from_secs(2);
    loop {
        match lines.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(line) => {
                text.push_str(&line);
                text.push('\n');
            }
            Err(_) => break,
        }
    }
    Ok((status.code(), text))
}

/// Reads `claude auth status`'s JSON. Fields other than `authMethod` are
/// read when present: an `email` (or `account.email`) and
/// `loginExpiresAt` (an RFC 3339 time, or `null`).
pub fn read_auth_status(text: &str) -> Result<ClaudeAuth, ClaudeCodeFailure> {
    let value: Value = serde_json::from_str(text.trim()).map_err(|error| {
        ClaudeCodeFailure::new(ClaudeCodeFailureKind::NotClaudeCode, error.to_string())
    })?;
    let Some(method) = value.get("authMethod").and_then(Value::as_str) else {
        return Err(ClaudeCodeFailure::new(
            ClaudeCodeFailureKind::NotClaudeCode,
            "auth status without authMethod",
        ));
    };
    let email = value
        .get("email")
        .or_else(|| {
            value
                .get("account")
                .and_then(|account| account.get("email"))
        })
        .and_then(Value::as_str)
        .filter(|email| !email.trim().is_empty())
        .map(str::to_owned);
    let ends_at = value
        .get("loginExpiresAt")
        .and_then(Value::as_str)
        .and_then(|at| humantime::parse_rfc3339_weak(at.trim_end_matches('Z')).ok())
        .map(|at: SystemTime| at);
    Ok(ClaudeAuth {
        sign_in: ClaudeSignIn::from_code(method),
        email,
        ends_at,
    })
}

/// What a plan run's events said.
#[derive(Debug, Default)]
pub struct RunEvents {
    /// `system/init`'s `apiKeySource`, once it came.
    pub key_source: Option<String>,
    /// The error of the last assistant message or retry that had one.
    pub error: Option<String>,
    /// A `rate_limit_event` refused the run.
    pub limit_refused: bool,
    /// The `result` event: whether it was a success.
    pub result: Option<Result<(), String>>,
    /// `api_error_status` of the result, when it had one.
    pub status: Option<u64>,
}

impl RunEvents {
    /// Reads one line of standard output. Lines that are not JSON, and
    /// events Bardo does not know, are ignored (a later Claude Code may
    /// add some).
    pub fn read(&mut self, line: &str) {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let kind = event.get("type").and_then(Value::as_str);
        let subtype = event.get("subtype").and_then(Value::as_str);
        match (kind, subtype) {
            (Some("system"), Some("init")) => {
                self.key_source = Some(
                    event
                        .get("apiKeySource")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                );
            }
            (Some("system"), Some("api_retry")) | (Some("assistant"), _) => {
                if let Some(error) = event.get("error").and_then(Value::as_str) {
                    self.error = Some(error.to_owned());
                }
            }
            (Some("rate_limit_event"), _) => {
                let status = event
                    .get("rate_limit_info")
                    .and_then(|info| info.get("status"))
                    .and_then(Value::as_str);
                if status == Some("rejected") {
                    self.limit_refused = true;
                }
            }
            (Some("result"), subtype) => {
                let is_error = event
                    .get("is_error")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                self.status = event.get("api_error_status").and_then(Value::as_u64);
                self.result = Some(if !is_error && subtype == Some("success") {
                    Ok(())
                } else {
                    let errors = event
                        .get("errors")
                        .and_then(Value::as_array)
                        .map(|errors| {
                            errors
                                .iter()
                                .filter_map(Value::as_str)
                                .collect::<Vec<_>>()
                                .join("; ")
                        })
                        .filter(|errors| !errors.is_empty());
                    let text = event.get("result").and_then(Value::as_str);
                    Err(errors
                        .or(text.map(str::to_owned))
                        .unwrap_or_else(|| subtype.unwrap_or("error").to_owned()))
                });
            }
            _ => {}
        }
    }

    /// Whether the plan pays for this run.
    pub fn plan_pays(&self) -> bool {
        self.key_source.as_deref() == Some("none")
    }

    /// The failure a run that did not succeed ends with.
    pub fn failure(&self, detail: String) -> ClaudeCodeFailure {
        use ClaudeCodeFailureKind as Kind;
        let kind = if self.limit_refused {
            Kind::LimitReached
        } else {
            match (self.error.as_deref(), self.status) {
                (
                    Some("authentication_failed" | "oauth_org_not_allowed" | "account_on_hold"),
                    _,
                )
                | (None, Some(401 | 403)) => Kind::SignInRefused,
                (Some("rate_limit" | "billing_error"), _) | (None, Some(429)) => Kind::LimitReached,
                (Some("model_not_found"), _) | (None, Some(404)) => Kind::ModelMissing,
                (Some("overloaded" | "server_error"), _) => Kind::Unreachable,
                _ => Kind::Failed,
            }
        };
        ClaudeCodeFailure::new(kind, detail)
    }
}

/// Why a plan run stopped before its request was written.
fn not_the_plan(source: &str) -> ClaudeCodeFailure {
    ClaudeCodeFailure::new(
        ClaudeCodeFailureKind::NotThePlan,
        format!("apiKeySource {source}"),
    )
}

/// A run's own folders, removed when it ends: `work`, empty, where Claude
/// Code runs, and beside it the instructions file.
struct RunFolder {
    root: PathBuf,
}

impl RunFolder {
    fn new(under: &Path) -> Result<Self, ClaudeCodeFailure> {
        let root = under.join(uuid::Uuid::new_v4().simple().to_string());
        std::fs::create_dir_all(root.join("work")).map_err(|error| {
            ClaudeCodeFailure::new(ClaudeCodeFailureKind::Unreachable, error.to_string())
        })?;
        Ok(Self { root })
    }

    fn work(&self) -> PathBuf {
        self.root.join("work")
    }

    fn write_instructions(&self, text: &str) -> Result<PathBuf, ClaudeCodeFailure> {
        let path = self.root.join("instructions.md");
        std::fs::write(&path, text).map_err(|error| {
            ClaudeCodeFailure::new(ClaudeCodeFailureKind::Unreachable, error.to_string())
        })?;
        Ok(path)
    }
}

impl Drop for RunFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// One plan run of `text` with `instructions`, read to its end. It is
/// ended at once, with nothing written, unless the plan pays; and once
/// `limit` has passed since it started.
pub fn run_once(
    program: &Path,
    runs_under: &Path,
    settings: &PlanRunSettings,
    instructions: &str,
    text: &str,
    limit: Duration,
) -> Result<RunEvents, ClaudeCodeFailure> {
    let folder = RunFolder::new(runs_under)?;
    let instructions = folder.write_instructions(instructions)?;
    let args = plan_arguments(settings, &instructions);
    let started = Instant::now();
    let mut running = Running::start(program, &args, &folder.work())?;
    let stdin = running.stdin();
    let (lines, errors) = running.output();
    let mut events = RunEvents::default();
    let unreachable =
        |detail: &str| ClaudeCodeFailure::new(ClaudeCodeFailureKind::Unreachable, detail);

    // Nothing is written before the run has said who pays.
    let start_by = started + START_TIMEOUT.min(limit);
    while events.key_source.is_none() {
        match lines.recv_timeout(start_by.saturating_duration_since(Instant::now())) {
            Ok(line) => events.read(&line),
            Err(RecvTimeoutError::Timeout) => {
                return Err(unreachable("no system/init in time"));
            }
            Err(RecvTimeoutError::Disconnected) => {
                drop(running);
                let said = errors
                    .recv_timeout(Duration::from_secs(2))
                    .unwrap_or_default();
                return Err(unreachable(&format!(
                    "ended before system/init: {}",
                    said.trim()
                )));
            }
        }
    }
    if !events.plan_pays() {
        let source = events.key_source.clone().unwrap_or_default();
        drop(stdin);
        running.end();
        return Err(not_the_plan(&source));
    }
    let Some(mut stdin) = stdin else {
        return Err(unreachable("no standard input"));
    };
    let written = writeln!(stdin, "{}", user_message(text)).and_then(|()| stdin.flush());
    drop(stdin);
    if let Err(error) = written {
        return Err(unreachable(&error.to_string()));
    }
    let until = started + limit;
    while events.result.is_none() {
        match lines.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(line) => events.read(&line),
            Err(RecvTimeoutError::Timeout) => {
                return Err(ClaudeCodeFailure::new(
                    ClaudeCodeFailureKind::Failed,
                    "no result in time",
                ));
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = running.wait(Duration::from_secs(5));
    let said = errors
        .recv_timeout(Duration::from_millis(500))
        .unwrap_or_default();
    match &events.result {
        Some(Ok(())) => Ok(events),
        Some(Err(detail)) => {
            let detail = detail.clone();
            Err(events.failure(detail))
        }
        None => Err(events.failure(format!(
            "ended without a result ({status:?}): {}",
            said.trim()
        ))),
    }
}

/// The user's Claude Code, as found on this computer.
pub struct LocalClaudeCode {
    /// Where the runs' folders go (under the data home).
    runs_under: PathBuf,
}

impl LocalClaudeCode {
    pub fn new(runs_under: PathBuf) -> Self {
        Self { runs_under }
    }

    /// An empty folder to run a short question from.
    fn ask_in(&self) -> Result<RunFolder, ClaudeCodeFailure> {
        RunFolder::new(&self.runs_under)
    }
}

impl ClaudeCode for LocalClaudeCode {
    fn find(&self) -> Vec<PathBuf> {
        find_installations(
            std::env::var_os("PATH").as_deref(),
            std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .map(PathBuf::from)
                .as_deref(),
        )
    }

    fn version(&self, program: &Path) -> Result<ClaudeCodeVersion, ClaudeCodeFailure> {
        let folder = self.ask_in()?;
        let (_, text) = ask(program, &["--version"], &folder.work(), ASK_TIMEOUT)?;
        ClaudeCodeVersion::parse(&text).ok_or_else(|| {
            ClaudeCodeFailure::new(
                ClaudeCodeFailureKind::NotClaudeCode,
                text.chars().take(200).collect::<String>(),
            )
        })
    }

    fn auth_status(&self, program: &Path) -> Result<ClaudeAuth, ClaudeCodeFailure> {
        let folder = self.ask_in()?;
        // It exits with 1 when not signed in, with the same JSON.
        let (_, text) = ask(program, &["auth", "status"], &folder.work(), ASK_TIMEOUT)?;
        read_auth_status(&text)
    }

    fn tiny_run(&self, program: &Path) -> Result<(), ClaudeCodeFailure> {
        run_once(
            program,
            &self.runs_under,
            &PlanRunSettings::tiny(),
            TINY_INSTRUCTIONS,
            TINY_PROMPT,
            TINY_RUN_TIMEOUT,
        )
        .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        pairs
            .iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(value)))
            .collect()
    }

    #[test]
    fn a_plan_run_drops_every_credential_and_provider_switch() {
        let kept = plan_environment(vars(&[
            ("PATH", "C:\\bin"),
            ("ANTHROPIC_API_KEY", "sk-ant-x"),
            ("anthropic_auth_token", "t"),
            ("ANTHROPIC_BASE_URL", "https://proxy"),
            ("ANTHROPIC_PROFILE", "work"),
            ("ANTHROPIC_FEDERATION_RULE_ID", "r"),
            ("ANTHROPIC_ORGANIZATION_ID", "o"),
            ("CLAUDE_CODE_USE_BEDROCK", "1"),
            ("CLAUDE_CODE_USE_VERTEX", "1"),
            ("CLAUDE_CODE_USE_SOMETHING_LATER", "1"),
            ("CLAUDE_CODE_SIMPLE", "1"),
            ("CLAUDE_CONFIG_DIR", "D:\\claude"),
            ("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "0"),
        ]));
        assert_eq!(
            kept,
            vars(&[
                ("PATH", "C:\\bin"),
                ("CLAUDE_CONFIG_DIR", "D:\\claude"),
                ("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1"),
            ])
        );
    }

    #[test]
    fn the_arguments_isolate_the_run_and_carry_no_text() {
        let args = plan_arguments(&PlanRunSettings::tiny(), Path::new("i.md"));
        let args: Vec<String> = args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let has = |pair: &[&str]| args.windows(pair.len()).any(|window| window == pair);
        assert!(has(&["--input-format", "stream-json"]));
        assert!(has(&["--output-format", "stream-json"]));
        assert!(has(&["--system-prompt-file", "i.md"]));
        assert!(has(&["--tools", ""]));
        assert!(has(&["--permission-mode", "dontAsk"]));
        assert!(has(&["--permission-prompts", "none"]));
        assert!(has(&["--model", claude::QUICK_MODEL]));
        assert!(has(&["--effort", "low"]));
        for flag in [
            "-p",
            "--verbose",
            "--safe-mode",
            "--strict-mcp-config",
            "--disable-slash-commands",
            "--no-session-persistence",
        ] {
            assert!(args.iter().any(|arg| arg == flag), "{flag}");
        }
        assert!(!args.iter().any(|arg| arg == "--bare"));
        assert!(!args.iter().any(|arg| arg.contains(TINY_PROMPT)));
    }

    #[test]
    fn the_request_is_one_stream_json_user_message() {
        let line = user_message("Olá \"mundo\"\nline two");
        assert!(!line.contains('\n'));
        let value: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["type"], "user");
        assert_eq!(value["message"]["role"], "user");
        assert_eq!(
            value["message"]["content"][0]["text"],
            "Olá \"mundo\"\nline two"
        );
    }

    #[test]
    fn auth_status_is_read_with_what_it_has() {
        let auth = read_auth_status(
            r#"{"loggedIn":true,"authMethod":"claude.ai","email":"a@example.com",
                "loginExpiresAt":"2026-11-23T17:04:11.000Z","configDirectory":"C:\\u"}"#,
        )
        .unwrap();
        assert_eq!(auth.sign_in, ClaudeSignIn::ClaudeAi);
        assert_eq!(auth.email.as_deref(), Some("a@example.com"));
        assert_eq!(
            auth.ends_at,
            Some(humantime::parse_rfc3339("2026-11-23T17:04:11Z").unwrap())
        );
        let none =
            read_auth_status(r#"{"loggedIn":false,"authMethod":"none","loginExpiresAt":null}"#)
                .unwrap();
        assert_eq!(none.sign_in, ClaudeSignIn::None);
        assert_eq!((none.email, none.ends_at), (None, None));
        assert_eq!(
            read_auth_status("Logged in").unwrap_err().kind,
            ClaudeCodeFailureKind::NotClaudeCode
        );
        assert_eq!(
            read_auth_status("{}").unwrap_err().kind,
            ClaudeCodeFailureKind::NotClaudeCode
        );
    }

    #[test]
    fn events_tell_the_failures_apart() {
        let failure = |lines: &[&str]| {
            let mut events = RunEvents::default();
            for line in lines {
                events.read(line);
            }
            events.failure(String::new()).kind
        };
        use ClaudeCodeFailureKind as Kind;
        assert_eq!(
            failure(&[r#"{"type":"assistant","error":"authentication_failed","message":{}}"#]),
            Kind::SignInRefused
        );
        assert_eq!(
            failure(&[r#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected"}}"#]),
            Kind::LimitReached
        );
        assert_eq!(
            failure(&[
                r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed_warning"}}"#
            ]),
            Kind::Failed
        );
        assert_eq!(
            failure(&[r#"{"type":"assistant","error":"model_not_found","message":{}}"#]),
            Kind::ModelMissing
        );
        assert_eq!(
            failure(&[r#"{"type":"system","subtype":"api_retry","error":"overloaded"}"#]),
            Kind::Unreachable
        );
        assert_eq!(
            failure(&[
                r#"{"type":"result","subtype":"error_during_execution","is_error":true,"api_error_status":429}"#
            ]),
            Kind::LimitReached
        );
        assert_eq!(
            failure(&["not json", r#"{"type":"something_new"}"#]),
            Kind::Failed
        );
    }

    #[test]
    fn only_a_none_key_source_lets_the_plan_pay() {
        let mut events = RunEvents::default();
        assert!(!events.plan_pays());
        events.read(r#"{"type":"system","subtype":"init","apiKeySource":"ANTHROPIC_API_KEY"}"#);
        assert!(!events.plan_pays());
        events.read(r#"{"type":"system","subtype":"init","apiKeySource":"none"}"#);
        assert!(events.plan_pays());
        let mut missing = RunEvents::default();
        missing.read(r#"{"type":"system","subtype":"init"}"#);
        assert_eq!(missing.key_source.as_deref(), Some(""));
        assert!(!missing.plan_pays());
    }

    #[test]
    fn installations_are_found_on_path_then_in_the_native_folder() {
        let root = std::env::temp_dir().join(format!("bardo-find-{}", uuid::Uuid::new_v4()));
        let first = root.join("first");
        let second = root.join("second");
        let home = root.join("home");
        let native = home.join(".local").join("bin");
        for folder in [&first, &second, &native] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let name = PROGRAM_NAMES[0];
        std::fs::write(second.join(name), b"").unwrap();
        std::fs::write(native.join(name), b"").unwrap();
        // A folder named like the program is not a program.
        std::fs::create_dir_all(first.join(name)).unwrap();
        let path = std::env::join_paths([&first, &second, &second, &native]).unwrap();
        let found = find_installations(Some(&path), Some(&home));
        assert_eq!(found, vec![second.join(name), native.join(name)]);
        assert!(find_installations(None, None).is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }
}
