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
use std::time::{Duration, Instant};

use bardo_domain::{
    ClaudeAuth, ClaudeCode, ClaudeCodeFailure, ClaudeCodeFailureKind, ClaudeCodeVersion,
    ClaudeSignIn, GeneratedText, PlanLimit, PlanLimitStatus, ProviderFailure, Stop, TextFormat,
    TextRequest, TokenUsage,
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

/// What a plan run sets itself, whatever the user's environment says.
pub const SET_VARIABLES: &[&str] = &[
    "CLAUDE_CODE_DISABLE_AUTO_MEMORY",
    "DISABLE_AUTOUPDATER",
    "CLAUDE_CODE_MAX_OUTPUT_TOKENS",
];

/// The `request_id` of the `initialize` control request each run starts
/// with: its answer says who would pay, before any request is written.
pub const INITIALIZE_ID: &str = "bardo-initialize";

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

/// Looks for Claude Code on `PATH` (in each absolute folder of it, in
/// order, each name in [`PROGRAM_NAMES`]) and then in the native installer's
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
    // Folder by folder, as a shell resolves `claude`, so the card checks
    // the one the user's terminal runs. A relative folder would depend on
    // where Bardo was started from; it is skipped.
    for folder in folders.iter().filter(|folder| folder.is_absolute()) {
        for name in PROGRAM_NAMES {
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
    max_output_tokens: u32,
) -> Vec<(OsString, OsString)> {
    let mut kept: Vec<(OsString, OsString)> = inherited
        .into_iter()
        .filter(|(name, _)| {
            let name = name.to_string_lossy().to_ascii_uppercase();
            !DROPPED_VARIABLES.contains(&name.as_str())
                && !name.starts_with(DROPPED_PREFIX)
                && !SET_VARIABLES.contains(&name.as_str())
        })
        .collect();
    kept.extend([
        (
            OsString::from("CLAUDE_CODE_DISABLE_AUTO_MEMORY"),
            OsString::from("1"),
        ),
        // A run ended by its limit must never stop an update half way.
        (OsString::from("DISABLE_AUTOUPDATER"), OsString::from("1")),
        (
            OsString::from("CLAUDE_CODE_MAX_OUTPUT_TOKENS"),
            OsString::from(max_output_tokens.to_string()),
        ),
    ]);
    kept
}

/// What one plan run asks of Claude Code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanRunSettings {
    pub model: &'static str,
    pub effort: &'static str,
    pub max_turns: u32,
    pub max_output_tokens: u32,
    /// The JSON Schema of a JSON answer, compact, for `--json-schema`;
    /// `None` for prose.
    pub json_schema: Option<String>,
}

/// The turns a written answer may take: one, and room for Claude Code's
/// own structured-output tool to try a JSON answer again.
pub const WRITING_TURNS: u32 = 3;

/// The longest JSON Schema passed on the command line, in bytes. Windows
/// takes a command line of up to 32,767 characters; the rest of the
/// arguments and the paths fit in what this leaves. Every schema Bardo
/// writes with is a few kilobytes.
pub const LONGEST_SCHEMA: usize = 24_000;

/// How long `argument` is once quoted on a Windows command line: its
/// quotes and the backslashes before them are escaped, and it is put in
/// quotes. Counted for every platform, so a schema that fits here fits
/// there.
pub fn quoted_length(argument: &str) -> usize {
    argument.len() + 2 + argument.chars().filter(|c| matches!(c, '"' | '\\')).count()
}

impl PlanRunSettings {
    /// The tiny run of the check: the quick model at the lowest effort.
    pub fn tiny() -> Self {
        Self {
            model: claude::QUICK_MODEL,
            effort: claude::LOWEST_EFFORT,
            max_turns: 1,
            max_output_tokens: claude::LOWEST_MAX_TOKENS,
            json_schema: None,
        }
    }

    /// What `request` is run with: the model, effort and room the Claude
    /// API route sends it with (`claude::model_id`, `claude::effort_settings`,
    /// `claude::max_tokens`), and its schema when it asks for JSON, read
    /// and written again on one line.
    pub fn for_request(request: &TextRequest) -> Result<Self, ClaudeCodeFailure> {
        let (effort, _) = claude::effort_settings(request.effort);
        let json_schema = match &request.format {
            TextFormat::Prose => None,
            TextFormat::Json { schema } => {
                let value: Value = serde_json::from_str(schema).map_err(|error| {
                    ClaudeCodeFailure::new(
                        ClaudeCodeFailureKind::Failed,
                        format!("invalid output schema: {error}"),
                    )
                })?;
                Some(claude::closed_schema(value).to_string())
            }
        };
        Ok(Self {
            model: claude::model_id(request.model),
            effort,
            max_turns: WRITING_TURNS,
            max_output_tokens: claude::max_tokens(request.effort, request.answer_tokens),
            json_schema,
        })
    }
}

/// Whether `program` is a batch launcher (`claude.cmd`, an npm install):
/// `cmd.exe` reads its arguments again, so nothing but plain flags goes
/// on its command line.
pub fn is_batch_launcher(program: &Path) -> bool {
    program
        .extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("cmd") || extension.eq_ignore_ascii_case("bat")
        })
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
    // Claude Code takes a schema only inline (checked on 2.1.346: a path
    // is read as JSON and refused). The schema is Bardo's own, never the
    // user's text, and a run that would put it through `cmd.exe` is not
    // started (`PlanText::write`).
    if let Some(schema) = &settings.json_schema {
        args.push("--json-schema".into());
        args.push(schema.into());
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

/// The control request a run starts with, before any user message.
pub fn initialize_request() -> String {
    serde_json::json!({
        "type": "control_request",
        "request_id": INITIALIZE_ID,
        "request": { "subtype": "initialize" },
    })
    .to_string()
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

/// The user message of `request`, as `--input-format stream-json` takes
/// it: its pictures first, each after its label when it has one, then the
/// task, as the Claude API route sends them.
pub fn request_message(request: &TextRequest) -> String {
    use base64::Engine as _;
    let mut blocks: Vec<Value> = Vec::new();
    for image in &request.images {
        if let Some(label) = image.label.as_ref().filter(|label| !label.is_empty()) {
            blocks.push(serde_json::json!({ "type": "text", "text": label }));
        }
        blocks.push(serde_json::json!({
            "type": "image",
            "source": {
                "type": "base64",
                "media_type": image.format.mime(),
                "data": base64::engine::general_purpose::STANDARD.encode(&image.bytes),
            },
        }));
    }
    blocks.push(serde_json::json!({ "type": "text", "text": request.prompt }));
    serde_json::json!({
        "type": "user",
        "message": { "role": "user", "content": blocks },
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
        environment: Vec<(OsString, OsString)>,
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
            .envs(environment)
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
            // 193 is Windows' "not a valid application" (a script or a
            // shim without its extension); 8 is Unix's exec format error.
            let kind = match (error.kind(), error.raw_os_error()) {
                (std::io::ErrorKind::NotFound, _) => ClaudeCodeFailureKind::Missing,
                (std::io::ErrorKind::PermissionDenied, _) | (_, Some(193)) => {
                    ClaudeCodeFailureKind::NotClaudeCode
                }
                #[cfg(unix)]
                (_, Some(8)) => ClaudeCodeFailureKind::NotClaudeCode,
                _ => ClaudeCodeFailureKind::Unreachable,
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
    let environment = plan_environment(std::env::vars_os(), claude::LOWEST_MAX_TOKENS);
    let mut running = Running::start(program, &args, folder, environment)?;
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
    while let Ok(line) = lines.recv_timeout(until.saturating_duration_since(Instant::now())) {
        text.push_str(&line);
        text.push('\n');
    }
    Ok((status.code(), text))
}

/// Reads `claude auth status`'s JSON. Fields other than `authMethod` are
/// read when present: an `email` (or `account.email`) and
/// `loginExpiresAt` (an RFC 3339 time, or `null`).
pub fn read_auth_status(text: &str) -> Result<ClaudeAuth, ClaudeCodeFailure> {
    // A notice may come before the JSON: read from its first brace.
    let from = text.find('{').unwrap_or(0);
    let value: Value = serde_json::Deserializer::from_str(&text[from..])
        .into_iter::<Value>()
        .next()
        .and_then(Result::ok)
        .ok_or_else(|| {
            ClaudeCodeFailure::new(ClaudeCodeFailureKind::NotClaudeCode, "auth status not JSON")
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
        .and_then(|at| humantime::parse_rfc3339_weak(at.trim_end_matches('Z')).ok());
    let logged_in = value
        .get("loggedIn")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let first_party = value
        .get("apiProvider")
        .and_then(Value::as_str)
        .is_none_or(|provider| provider == "firstParty");
    let sign_in = if !first_party {
        // Bedrock, Vertex or another cloud would be billed, not the plan.
        ClaudeSignIn::ThirdParty
    } else if !logged_in {
        ClaudeSignIn::None
    } else {
        ClaudeSignIn::from_code(method)
    };
    Ok(ClaudeAuth {
        sign_in,
        email,
        ends_at,
    })
}

/// What a plan run's events said.
#[derive(Debug, Default)]
pub struct RunEvents {
    /// Who would pay, from the answer to the `initialize` control
    /// request: `apiProvider` and `apiKeySource` of its `account`, as
    /// `provider/key` (`-` for a missing field), once it came.
    pub key_source: Option<String>,
    /// `system/init`'s `apiKeySource`, which comes only once the request
    /// is written: a second look, for the record.
    pub init_key_source: Option<String>,
    /// The error of the last assistant message or retry that had one.
    pub error: Option<String>,
    /// A `rate_limit_event` refused the run.
    pub limit_refused: bool,
    /// The run's last `rate_limit_event`, as it came (#549).
    pub limit: Option<PlanLimit>,
    /// The `result` event: whether it was a success.
    pub result: Option<Result<(), String>>,
    /// `api_error_status` of the result, when it had one.
    pub status: Option<u64>,
    /// The model that answered, as the messages name it.
    pub model: Option<String>,
    /// What the run used, from its result: every token sent (those
    /// written to and read from the prompt cache included), the part read
    /// from the cache, and every token written.
    pub usage: Option<TokenUsage>,
    /// The result's text (`result`).
    pub answer: Option<String>,
    /// The result's `structured_output`, for a JSON answer.
    pub structured: Option<Value>,
    /// The result's `stop_reason`, such as `max_tokens`.
    pub stop_reason: Option<String>,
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
            (Some("control_response"), _) => {
                let Some(response) = event.get("response") else {
                    return;
                };
                if response.get("request_id").and_then(Value::as_str) != Some(INITIALIZE_ID) {
                    return;
                }
                let account = response
                    .get("response")
                    .and_then(|answer| answer.get("account"));
                let field = |name: &str| {
                    account
                        .and_then(|account| account.get(name))
                        .and_then(Value::as_str)
                        .unwrap_or("-")
                        .to_owned()
                };
                self.key_source = Some(
                    if response.get("subtype").and_then(Value::as_str) == Some("success")
                        && account.is_some()
                    {
                        format!("{}/{}", field("apiProvider"), field("apiKeySource"))
                    } else {
                        "no account in the initialize answer".to_owned()
                    },
                );
            }
            (Some("system"), Some("init")) => {
                self.init_key_source = Some(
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
                if let Some(model) = event
                    .get("message")
                    .and_then(|message| message.get("model"))
                    .and_then(Value::as_str)
                    // Claude Code's own notices (a limit) name `<synthetic>`.
                    .filter(|model| !model.is_empty() && !model.starts_with('<'))
                {
                    self.model = Some(model.to_owned());
                }
            }
            (Some("rate_limit_event"), _) => {
                let info = event.get("rate_limit_info");
                let field = |name: &str| info.and_then(|info| info.get(name));
                let status = field("status").and_then(Value::as_str);
                if status == Some("rejected") {
                    self.limit_refused = true;
                }
                // The last event is the limit as it stands; one Bardo
                // cannot read leaves the one before.
                if let Some(limit) = status.and_then(|status| {
                    PlanLimit::from_event(
                        status,
                        field("utilization").and_then(Value::as_f64),
                        field("resetsAt").and_then(Value::as_u64),
                        field("errorCode").and_then(Value::as_str),
                        field("overageEnabled").and_then(Value::as_bool),
                    )
                }) {
                    self.limit = Some(limit);
                }
            }
            (Some("result"), subtype) => {
                let is_error = event
                    .get("is_error")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                self.status = event.get("api_error_status").and_then(Value::as_u64);
                self.usage = event.get("usage").map(read_run_usage);
                self.answer = event
                    .get("result")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                self.structured = event
                    .get("structured_output")
                    .filter(|value| !value.is_null())
                    .cloned();
                self.stop_reason = event
                    .get("stop_reason")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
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

    /// Whether the plan pays for this run: Anthropic's own service, with
    /// no API key of any source (a missing `apiKeySource` or `none`).
    pub fn plan_pays(&self) -> bool {
        matches!(
            self.key_source.as_deref(),
            Some("firstParty/-" | "firstParty/none")
        )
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
        let mut failure = ClaudeCodeFailure::new(kind, detail);
        if kind == Kind::LimitReached {
            failure.limit = self.limit;
        }
        failure
    }
}

/// A run's usage as Bardo counts tokens: every token sent, cache
/// included, with the part read back from the cache apart.
fn read_run_usage(usage: &Value) -> TokenUsage {
    let count = |name: &str| usage.get(name).and_then(Value::as_u64).unwrap_or(0);
    let cache_read = count("cache_read_input_tokens");
    TokenUsage {
        input_tokens: count("input_tokens")
            .saturating_add(count("cache_creation_input_tokens"))
            .saturating_add(cache_read),
        cached_input_tokens: cache_read,
        output_tokens: count("output_tokens"),
    }
}

/// Why a plan run stopped before its request was written.
fn not_the_plan(source: &str) -> ClaudeCodeFailure {
    ClaudeCodeFailure::new(
        ClaudeCodeFailureKind::NotThePlan,
        format!("would pay: {source}"),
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
    run_once_from(
        std::env::vars_os().collect(),
        program,
        runs_under,
        settings,
        instructions,
        text,
        limit,
    )
}

/// [`run_once`] from the `inherited` environment instead of Bardo's own.
pub fn run_once_from(
    inherited: Vec<(OsString, OsString)>,
    program: &Path,
    runs_under: &Path,
    settings: &PlanRunSettings,
    instructions: &str,
    text: &str,
    limit: Duration,
) -> Result<RunEvents, ClaudeCodeFailure> {
    run_plan(
        inherited,
        program,
        runs_under,
        settings,
        instructions,
        &user_message(text),
        RunWatch {
            stop: &Stop::never(),
            idle: limit,
            whole: Some(limit),
        },
    )
    .map_err(|failed| failed.failure)
}

/// How a plan run is watched.
pub struct RunWatch<'a> {
    /// Asked often: the run is ended once it says so.
    pub stop: &'a Stop,
    /// How long the run may say nothing once its request is written.
    pub idle: Duration,
    /// How long the whole run may take; `None` for no bound but `idle`.
    pub whole: Option<Duration>,
}

/// A plan run that did not end with a result.
#[derive(Debug)]
pub struct RunFailed {
    pub failure: ClaudeCodeFailure,
    /// Whether the request had been written to the run, so the plan may
    /// have counted it.
    pub written: bool,
    /// Whether the run was ended because `stop` asked.
    pub stopped: bool,
    /// What the run said until then.
    pub events: Box<RunEvents>,
}

/// How often a waiting run looks at `stop`, as the API route does.
const STOP_POLL: Duration = crate::idle::STOP_POLL;

/// One plan run of `message` (one stream-json user message) with
/// `instructions`, read to its end. It is ended at once, with nothing
/// written, unless the plan pays; when `stop` asks; once it has said
/// nothing for `watch.idle` after its request was written; and once
/// `watch.whole` has passed since it started.
pub fn run_plan(
    inherited: Vec<(OsString, OsString)>,
    program: &Path,
    runs_under: &Path,
    settings: &PlanRunSettings,
    instructions: &str,
    message: &str,
    watch: RunWatch<'_>,
) -> Result<RunEvents, RunFailed> {
    let before = |failure: ClaudeCodeFailure| RunFailed {
        failure,
        written: false,
        stopped: false,
        events: Box::default(),
    };
    if watch.stop.asked() {
        return Err(RunFailed {
            stopped: true,
            ..before(ClaudeCodeFailure::new(
                ClaudeCodeFailureKind::Unreachable,
                crate::http::GIVEN_UP_UNSENT,
            ))
        });
    }
    let folder = RunFolder::new(runs_under).map_err(before)?;
    let instructions = folder.write_instructions(instructions).map_err(before)?;
    let args = plan_arguments(settings, &instructions);
    let started = Instant::now();
    let whole_by = watch.whole.map(|whole| started + whole);
    let environment = plan_environment(inherited, settings.max_output_tokens);
    let mut running =
        Running::start(program, &args, &folder.work(), environment).map_err(before)?;
    let mut stdin = running.stdin();
    let (lines, errors) = running.output();
    let mut events = RunEvents::default();
    let unreachable =
        |detail: &str| ClaudeCodeFailure::new(ClaudeCodeFailureKind::Unreachable, detail);
    let failed = |failure: ClaudeCodeFailure, events: RunEvents, written: bool| RunFailed {
        failure,
        written,
        stopped: false,
        events: Box::new(events),
    };

    // Before any request, the run is asked who would pay. Claude Code
    // sends `system/init` only once a request has come, too late to stop
    // a key from paying; the `initialize` control request answers first.
    let asked = stdin
        .as_mut()
        .map(|stdin| writeln!(stdin, "{}", initialize_request()).and_then(|()| stdin.flush()));
    if !matches!(asked, Some(Ok(()))) {
        return Err(before(unreachable("could not ask who pays")));
    }
    let start_by = match whole_by {
        Some(whole_by) => whole_by.min(started + START_TIMEOUT),
        None => started + START_TIMEOUT,
    };
    while events.key_source.is_none() {
        let wait = start_by
            .saturating_duration_since(Instant::now())
            .min(STOP_POLL);
        match lines.recv_timeout(wait) {
            Ok(line) => events.read(&line),
            Err(RecvTimeoutError::Timeout) if watch.stop.asked() => {
                return Err(RunFailed {
                    stopped: true,
                    ..before(unreachable(crate::http::GIVEN_UP_UNSENT))
                });
            }
            Err(RecvTimeoutError::Timeout) if Instant::now() >= start_by => {
                return Err(before(unreachable("no answer to initialize in time")));
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                drop(running);
                let said = errors
                    .recv_timeout(Duration::from_secs(2))
                    .unwrap_or_default();
                return Err(before(unreachable(&format!(
                    "ended before saying who pays: {}",
                    said.trim()
                ))));
            }
        }
    }
    if !events.plan_pays() {
        let source = events.key_source.clone().unwrap_or_default();
        // Ended before its standard input closes, so it never reads an end.
        running.end();
        drop(stdin);
        return Err(failed(not_the_plan(&source), events, false));
    }
    if watch.stop.asked() {
        running.end();
        drop(stdin);
        return Err(RunFailed {
            stopped: true,
            ..failed(unreachable(crate::http::GIVEN_UP_UNSENT), events, false)
        });
    }
    let Some(mut stdin) = stdin else {
        return Err(failed(unreachable("no standard input"), events, false));
    };
    let written = writeln!(stdin, "{message}").and_then(|()| stdin.flush());
    drop(stdin);
    if let Err(error) = written {
        // A pipe that broke while the request went in: part of it may
        // have reached the run.
        return Err(failed(
            ClaudeCodeFailure::new(ClaudeCodeFailureKind::Failed, error.to_string()),
            events,
            true,
        ));
    }
    let mut heard = Instant::now();
    while events.result.is_none() {
        match lines.recv_timeout(STOP_POLL) {
            Ok(line) => {
                heard = Instant::now();
                events.read(&line);
            }
            Err(RecvTimeoutError::Timeout) => {
                let now = Instant::now();
                if watch.stop.asked() {
                    running.end();
                    return Err(RunFailed {
                        stopped: true,
                        ..failed(
                            ClaudeCodeFailure::new(
                                ClaudeCodeFailureKind::Failed,
                                "given up while the plan was writing",
                            ),
                            events,
                            true,
                        )
                    });
                }
                if now.duration_since(heard) >= watch.idle {
                    running.end();
                    return Err(failed(
                        ClaudeCodeFailure::new(
                            ClaudeCodeFailureKind::Failed,
                            format!("said nothing for {} s", watch.idle.as_secs()),
                        ),
                        events,
                        true,
                    ));
                }
                if whole_by.is_some_and(|whole_by| now >= whole_by) {
                    running.end();
                    return Err(failed(
                        ClaudeCodeFailure::new(ClaudeCodeFailureKind::Failed, "no result in time"),
                        events,
                        true,
                    ));
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = running.wait(Duration::from_secs(5));
    let said = errors
        .recv_timeout(Duration::from_millis(500))
        .unwrap_or_default();
    match events.result.clone() {
        Some(Ok(())) => Ok(events),
        Some(Err(detail)) => {
            let failure = events.failure(detail);
            Err(failed(failure, events, true))
        }
        None => {
            let failure = events.failure(format!(
                "ended without a result ({status:?}): {}",
                said.trim()
            ));
            Err(failed(failure, events, true))
        }
    }
}

/// How long a plan run may say nothing once its request is written,
/// as long as the API route lets a stream stay silent (`crates/ai/src/idle.rs`).
pub const IDLE_LIMIT: Duration = Duration::from_secs(5 * 60);

/// How many plan runs go at once.
pub const RUNS_AT_ONCE: usize = 2;

/// At most [`RUNS_AT_ONCE`] plan runs at a time. A request that waits for
/// its turn gives it up when `stop` asks, having sent nothing.
#[derive(Debug, Default)]
pub struct RunLimiter {
    running: std::sync::Mutex<usize>,
    freed: std::sync::Condvar,
}

/// A turn to run, given back when dropped.
pub struct Turn<'a> {
    limiter: &'a RunLimiter,
}

impl RunLimiter {
    /// Waits for a turn; `None` when `stop` asked meanwhile.
    pub fn turn(&self, stop: &Stop) -> Option<Turn<'_>> {
        let mut running = self.running.lock().unwrap_or_else(|e| e.into_inner());
        while *running >= RUNS_AT_ONCE {
            if stop.asked() {
                return None;
            }
            running = self
                .freed
                .wait_timeout(running, STOP_POLL)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        if stop.asked() {
            return None;
        }
        *running += 1;
        Some(Turn { limiter: self })
    }

    /// The runs going now.
    pub fn running(&self) -> usize {
        *self.running.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut running = self
            .limiter
            .running
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *running = running.saturating_sub(1);
        self.limiter.freed.notify_one();
    }
}

/// What a plan run that did not answer means for the text it was asked
/// for, as the Claude API route reads the same failures: a run ended
/// before its request was written cost nothing; one ended after it may
/// have drawn from the plan.
pub fn text_failure(failed: RunFailed, asked: &str) -> ProviderFailure {
    use ClaudeCodeFailureKind as Kind;
    use bardo_domain::ProviderFailureKind as Fails;
    let RunFailed {
        failure,
        written,
        stopped,
        events,
    } = failed;
    let detail = format!("Claude plan: {}", failure.detail);
    let failure_limit = failure
        .limit
        .filter(|limit| limit.status == PlanLimitStatus::Refused);
    let model = events.model.clone().unwrap_or_else(|| asked.to_owned());
    let kind = match (failure.kind, written) {
        (_, false) if stopped => Fails::Unreachable,
        (_, true) if stopped => Fails::AnswerLost,
        (Kind::Missing | Kind::NotClaudeCode | Kind::NotThePlan | Kind::SignInRefused, _) => {
            Fails::Rejected
        }
        (Kind::LimitReached, _) => Fails::LimitReached,
        (Kind::ModelMissing, _) => {
            return ProviderFailure::new(
                Fails::NotAllowed,
                format!("Claude plan: the plan does not include the model {model}"),
            )
            .by(bardo_domain::Provider::ClaudePlan);
        }
        (Kind::Unreachable, _) => Fails::Unreachable,
        (Kind::Failed, false) => Fails::Unreachable,
        // A run that answered with an error Bardo does not tell apart
        // (a prompt too long, a picture refused) is read as the API
        // route reads the same error; one that ended with no result
        // after its request went in may have drawn from the plan.
        (Kind::Failed, true) if events.result.is_some() => Fails::Unexpected,
        (Kind::Failed, true) => Fails::AnswerLost,
    };
    let mut failure = ProviderFailure::new(kind, detail).by(bardo_domain::Provider::ClaudePlan);
    if kind == Fails::LimitReached {
        // A limit Claude Code reported only as an error (`rate_limit`,
        // `billing_error`, a 429) is the plan's too, with no reset time.
        failure = failure.limited(failure_limit.map_or(
            bardo_domain::LimitReason::PlanLimit { resets_at: None },
            |limit| limit.reason(),
        ));
    }
    match events.usage {
        Some(usage) if usage != TokenUsage::default() => failure.billed(model, usage.into()),
        _ => failure,
    }
}

/// The text a plan run that ended with a result wrote, read as the
/// Claude API route reads an answer: a JSON request's answer is its
/// `structured_output`, and one that ends without it, or an answer cut
/// at the token limit, fails as an unreadable answer, with what it used.
pub fn read_text(
    events: RunEvents,
    json: bool,
    asked: &str,
) -> Result<GeneratedText, ProviderFailure> {
    use bardo_domain::ProviderFailureKind as Fails;
    let model = events.model.clone().unwrap_or_else(|| asked.to_owned());
    let usage = events.usage.unwrap_or_default();
    let unexpected = |detail: &str| {
        let failure = ProviderFailure::new(Fails::Unexpected, format!("Claude plan: {detail}"))
            .by(bardo_domain::Provider::ClaudePlan);
        if usage == TokenUsage::default() {
            failure
        } else {
            failure.billed(model.clone(), usage.into())
        }
    };
    if events.stop_reason.as_deref() == Some("max_tokens") {
        return Err(unexpected("the answer was cut at the token limit"));
    }
    if events.stop_reason.as_deref() == Some(claude::SCHEMA_FAILED) {
        return Err(unexpected(
            "the answer never matched the shape it was asked for",
        ));
    }
    let text = if json {
        match &events.structured {
            Some(value) => value.to_string(),
            None => return Err(unexpected("the answer has no structured output")),
        }
    } else {
        events.answer.clone().unwrap_or_default()
    };
    if text.trim().is_empty() {
        return Err(unexpected("the answer has no text"));
    }
    Ok(GeneratedText {
        text,
        model,
        usage,
        provider: bardo_domain::Provider::ClaudePlan,
    })
}

/// The user's Claude Code, as found on this computer.
pub struct LocalClaudeCode {
    /// Where the runs' folders go (under the data home).
    runs_under: PathBuf,
    /// At most two plan runs at a time.
    limiter: RunLimiter,
    /// The plan's limit as the latest run that reported one put it.
    limit: LimitKept,
}

/// The plan's limit as the latest run of this session reported it,
/// shared by every run.
#[derive(Debug, Default)]
pub struct LimitKept(std::sync::Mutex<Option<PlanLimit>>);

impl LimitKept {
    /// Keeps `limit` when the run reported one; a run that said nothing
    /// about the limit leaves the last report.
    pub fn keep(&self, limit: Option<PlanLimit>) {
        if let Some(limit) = limit {
            *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(limit);
        }
    }

    pub fn last(&self) -> Option<PlanLimit> {
        *self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl LocalClaudeCode {
    /// Runs go under `runs_under`. What an earlier session left there (a
    /// run's process may hold its folder a moment after it ends) is
    /// removed now: no run of this session has started yet.
    pub fn new(runs_under: PathBuf) -> Self {
        if let Ok(entries) = std::fs::read_dir(&runs_under) {
            for entry in entries.flatten() {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
        Self {
            runs_under,
            limiter: RunLimiter::default(),
            limit: LimitKept::default(),
        }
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
        let _turn = self.limiter.turn(&Stop::never());
        let ran = run_once(
            program,
            &self.runs_under,
            &PlanRunSettings::tiny(),
            TINY_INSTRUCTIONS,
            TINY_PROMPT,
            TINY_RUN_TIMEOUT,
        );
        match &ran {
            Ok(events) => self.limit.keep(events.limit),
            Err(failure) => self.limit.keep(failure.limit),
        }
        ran.map(|_| ())
    }

    fn plan_limit(&self) -> Option<PlanLimit> {
        self.limit.last()
    }

    fn write(
        &self,
        program: &Path,
        request: &TextRequest,
        stop: &Stop,
    ) -> Result<GeneratedText, ProviderFailure> {
        write_text(
            std::env::vars_os().collect(),
            program,
            &self.runs_under,
            SessionRuns {
                limiter: &self.limiter,
                limit: &self.limit,
            },
            request,
            stop,
            IDLE_LIMIT,
        )
    }
}

/// What every plan run of a session shares: the turns to run, and the
/// plan's limit as the latest run reported it.
#[derive(Debug, Clone, Copy)]
pub struct SessionRuns<'a> {
    pub limiter: &'a RunLimiter,
    pub limit: &'a LimitKept,
}

/// [`ClaudeCode::write`] from the `inherited` environment, with `idle` as
/// the silence a run may keep.
pub fn write_text(
    inherited: Vec<(OsString, OsString)>,
    program: &Path,
    runs_under: &Path,
    session: SessionRuns<'_>,
    request: &TextRequest,
    stop: &Stop,
    idle: Duration,
) -> Result<GeneratedText, ProviderFailure> {
    let SessionRuns { limiter, limit } = session;
    use bardo_domain::ProviderFailureKind as Fails;
    let asked = claude::model_id(request.model);
    let refused = |kind: Fails, detail: String| {
        ProviderFailure::new(kind, format!("Claude plan: {detail}"))
            .by(bardo_domain::Provider::ClaudePlan)
    };
    let settings = PlanRunSettings::for_request(request)
        .map_err(|failure| refused(Fails::Unexpected, failure.detail))?;
    if let Some(schema) = &settings.json_schema {
        if is_batch_launcher(program) {
            return Err(refused(
                Fails::LimitReached,
                "a JSON answer needs Claude Code's own program (claude.exe), not a claude.cmd launcher"
                    .to_owned(),
            )
            .limited(bardo_domain::LimitReason::PlanCannotTake));
        }
        let quoted = quoted_length(schema);
        if quoted > LONGEST_SCHEMA {
            return Err(refused(
                Fails::Unexpected,
                format!(
                    "the answer's schema is too long for a plan run ({quoted} characters quoted)"
                ),
            ));
        }
    }
    let Some(_turn) = limiter.turn(stop) else {
        return Err(refused(
            Fails::Unreachable,
            crate::http::GIVEN_UP_UNSENT.to_owned(),
        ));
    };
    let json = settings.json_schema.is_some();
    let events = run_plan(
        inherited,
        program,
        runs_under,
        &settings,
        &request.instructions,
        &request_message(request),
        RunWatch {
            stop,
            idle,
            whole: None,
        },
    )
    .map_err(|failed| {
        // Any event the run got to say is kept, a refusal included.
        limit.keep(failed.events.limit);
        text_failure(failed, asked)
    })?;
    limit.keep(events.limit);
    read_text(events, json, asked)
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
        let kept = plan_environment(
            vars(&[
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
                ("disable_autoupdater", "0"),
                ("CLAUDE_CODE_MAX_OUTPUT_TOKENS", "64000"),
            ]),
            512,
        );
        assert_eq!(
            kept,
            vars(&[
                ("PATH", "C:\\bin"),
                ("CLAUDE_CONFIG_DIR", "D:\\claude"),
                ("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1"),
                ("DISABLE_AUTOUPDATER", "1"),
                ("CLAUDE_CODE_MAX_OUTPUT_TOKENS", "512"),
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
        // As Claude Code 2.1.346 answers with no sign-in.
        let recorded = read_auth_status(
            r#"{"loggedIn":false,"authMethod":"none","apiProvider":"firstParty",
                "configDirectory":"/home/u/.claude","loginExpiresAt":null}"#,
        )
        .unwrap();
        assert_eq!(recorded.sign_in, ClaudeSignIn::None);
        // Signed out, whatever the method says; a cloud pays, not the plan.
        let out = read_auth_status(r#"{"loggedIn":false,"authMethod":"claude.ai"}"#).unwrap();
        assert_eq!(out.sign_in, ClaudeSignIn::None);
        let cloud = read_auth_status(
            r#"{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"bedrock"}"#,
        )
        .unwrap();
        assert_eq!(cloud.sign_in, ClaudeSignIn::ThirdParty);
        // A notice before the JSON does not hide it.
        let noticed = read_auth_status(
            "Update available: 2.1.400\n{\"loggedIn\":true,\"authMethod\":\"claude.ai\"}\n",
        )
        .unwrap();
        assert_eq!(noticed.sign_in, ClaudeSignIn::ClaudeAi);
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
    fn only_anthropic_with_no_key_lets_the_plan_pay() {
        // The `account` of Claude Code 2.1.346's answer to `initialize`, as
        // recorded with no sign-in and each credential in turn.
        let answer = |account: &str| {
            let mut events = RunEvents::default();
            events.read(&format!(
                r#"{{"type":"control_response","response":{{"subtype":"success","request_id":"{INITIALIZE_ID}","response":{{"commands":[],"account":{account},"pid":1}}}}}}"#
            ));
            events
        };
        assert!(!RunEvents::default().plan_pays());
        assert!(answer(r#"{"tokenSource":"none","apiProvider":"firstParty"}"#).plan_pays());
        assert!(answer(r#"{"tokenSource":"claude.ai","apiProvider":"firstParty"}"#).plan_pays());
        assert!(
            answer(r#"{"tokenSource":"CLAUDE_CODE_OAUTH_TOKEN","apiProvider":"firstParty"}"#)
                .plan_pays()
        );
        let key = answer(
            r#"{"tokenSource":"none","apiKeySource":"ANTHROPIC_API_KEY","apiProvider":"firstParty"}"#,
        );
        assert!(!key.plan_pays());
        assert_eq!(
            key.key_source.as_deref(),
            Some("firstParty/ANTHROPIC_API_KEY")
        );
        assert!(!answer(r#"{"apiProvider":"bedrock"}"#).plan_pays());
        assert!(!answer(r#"{"tokenSource":"none"}"#).plan_pays());
        assert!(!answer("null").plan_pays());
        // Another request's answer, and `system/init`, never decide it.
        let mut other = RunEvents::default();
        other.read(r#"{"type":"control_response","response":{"subtype":"success","request_id":"x","response":{"account":{"apiProvider":"firstParty"}}}}"#);
        other.read(r#"{"type":"system","subtype":"init","apiKeySource":"none"}"#);
        assert!(!other.plan_pays());
        assert_eq!(other.init_key_source.as_deref(), Some("none"));
        // The question itself is one line of stream-json.
        let asked: Value = serde_json::from_str(&initialize_request()).unwrap();
        assert_eq!(asked["request"]["subtype"], "initialize");
        assert_eq!(asked["request_id"], INITIALIZE_ID);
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
        // A relative folder is skipped, wherever Bardo started from.
        let relative = PathBuf::from("bin");
        let path = std::env::join_paths([&relative, &first, &second, &second, &native]).unwrap();
        let found = find_installations(Some(&path), Some(&home));
        assert_eq!(found, vec![second.join(name), native.join(name)]);
        // Folder by folder, as a shell finds it: an earlier folder's
        // second name comes before a later folder's first.
        if let [_, later_name, ..] = PROGRAM_NAMES {
            std::fs::write(first.join(later_name), b"").unwrap();
            let found = find_installations(Some(&path), None);
            assert_eq!(
                found,
                vec![first.join(later_name), second.join(name), native.join(name)]
            );
        }
        assert!(find_installations(None, None).is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }
}
