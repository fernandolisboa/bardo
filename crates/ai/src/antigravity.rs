//! The user's own Antigravity command line (`agy`, #577, ADR-0061,
//! `docs/spec/openai-and-google.md`, *The Google AI plan*): finding it,
//! asking its version, sign-in, models and quota, reading who its settings
//! say pays, and the isolated tiny run of the plan's check.
//!
//! Bardo runs the unmodified program the user installed and signed in to,
//! in the headless mode Google documents, as the user would in a terminal.
//! It never starts a sign-in, never reads the program's tokens, never
//! writes its settings and never passes `--dangerously-skip-permissions`.
//! A plan run:
//!
//! - starts with no window, inside the Windows Job Object the Claude plan's
//!   launcher holds its runs in ([`claude_code::Running`]);
//! - runs from an empty folder of its own, with its session settings in a
//!   file beside that folder (`--settings <file>`, applied to this run
//!   only and never saved by the program);
//! - gets the environment it inherits minus every variable that sends the
//!   requests to a key or a cloud project instead of the plan;
//! - denies every tool: `toolPermission: "strict"` (the program asks
//!   before every tool action, and a headless run cannot be asked, so it
//!   is denied) and a deny rule on every action, in default mode
//!   (`agentMode: ""`, never auto), with AI credits off for the run;
//! - trusts nothing before its `init` event shows the `strict` permission
//!   mode, and is ended at once by a tool step that was not denied. The
//!   check's fixed tiny message (nothing of the user's) is the one thing
//!   written before `init` when `init` has not come in time, since the
//!   program may send it only once a message arrives; its answer still
//!   counts only with `init` showing the tools denied.

use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant, SystemTime};

use bardo_domain::{
    Antigravity, AntigravityFailure, AntigravityFailureKind as Kind, AntigravityModels,
    AntigravityQuota, AntigravitySettings, AntigravityVersion, ClaudeCodeFailure,
    ClaudeCodeFailureKind, GeneratedText, LimitReason, Provider, ProviderFailure,
    ProviderFailureKind as Fails, QuotaBucket, Stop, TextFormat, TextRequest, TinyRunReport,
    TokenUsage,
};
use serde_json::Value;

use crate::claude_code::{RunLimiter, Running};

/// The names the program is installed under, in the order they are looked
/// for in each place. The installers put `agy.exe` (Windows) or `agy`.
#[cfg(windows)]
pub const PROGRAM_NAMES: &[&str] = &["agy.exe"];
#[cfg(not(windows))]
pub const PROGRAM_NAMES: &[&str] = &["agy"];

/// The variables a plan run never inherits: each sends the requests to a
/// Gemini key, Application Default Credentials or a cloud project instead
/// of the plan.
pub const DROPPED_VARIABLES: &[&str] = &[
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "GOOGLE_APPLICATION_CREDENTIALS",
    "GOOGLE_CLOUD_PROJECT",
    "GOOGLE_GENAI_USE_VERTEXAI",
];

/// The prefix of the program's switches to Application Default
/// Credentials (`AGY_ADC_AUTH` and any later one).
pub const DROPPED_PREFIX: &str = "AGY_ADC";

/// Every action a permission rule can name (the CLI's table, and
/// `download_url` from the app's), denied for every target.
pub const DENIED_ACTIONS: &[&str] = &[
    "read_file",
    "write_file",
    "read_url",
    "execute_url",
    "download_url",
    "command",
    "mcp",
];

/// The permission mode a run's `init` event must report: the one
/// `toolPermission: "strict"` sets.
pub const STRICT: &str = "strict";

/// How long `agy --version` and the other questions may take.
pub const ASK_TIMEOUT: Duration = Duration::from_secs(30);

/// How long a run is given to report its `init` event before the tiny
/// message is written anyway (it says nothing of the user's).
pub const INIT_WAIT: Duration = Duration::from_secs(15);

/// How long the tiny run of the check may take as a whole.
pub const TINY_RUN_TIMEOUT: Duration = Duration::from_secs(120);

/// What the tiny run asks: one word back, nothing else. The program has
/// no flag that replaces its own system prompt, so instructions travel at
/// the top of the one user message (#578 does the same).
pub const TINY_PROMPT: &str = "Reply with the single word OK. Use no tools.";

/// Where the program keeps its settings, under the user's home.
pub fn settings_file(home: &Path) -> PathBuf {
    home.join(".gemini")
        .join("antigravity-cli")
        .join("settings.json")
}

/// Looks for the program on `PATH` (each absolute folder, in order) and
/// then in the installer's folder: `%LOCALAPPDATA%\agy\bin` on Windows,
/// `<home>/.local/bin` elsewhere. Each file is listed once.
pub fn find_installations(path: Option<&OsStr>, installer_folder: Option<&Path>) -> Vec<PathBuf> {
    let folders: Vec<PathBuf> = path
        .map(|path| std::env::split_paths(path).collect())
        .unwrap_or_default();
    let mut found: Vec<PathBuf> = Vec::new();
    let mut add = |candidate: PathBuf| {
        if candidate.is_file() && !found.iter().any(|known| same_file(known, &candidate)) {
            found.push(candidate);
        }
    };
    for folder in folders.iter().filter(|folder| folder.is_absolute()) {
        for name in PROGRAM_NAMES {
            add(folder.join(name));
        }
    }
    if let Some(folder) = installer_folder {
        for name in PROGRAM_NAMES {
            add(folder.join(name));
        }
    }
    found
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ if cfg!(windows) => {
            a.as_os_str().to_string_lossy().to_lowercase()
                == b.as_os_str().to_string_lossy().to_lowercase()
        }
        _ => a == b,
    }
}

/// The installer's folder on this computer.
pub fn installer_folder() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(|base| PathBuf::from(base).join("agy").join("bin"))
    } else {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local").join("bin"))
    }
}

/// The environment of a plan run: the one given, minus
/// [`DROPPED_VARIABLES`] and the `AGY_ADC*` switches (names compared
/// without case, as Windows does).
pub fn plan_environment(
    inherited: impl IntoIterator<Item = (OsString, OsString)>,
) -> Vec<(OsString, OsString)> {
    inherited
        .into_iter()
        .filter(|(name, _)| {
            let name = name.to_string_lossy().to_ascii_uppercase();
            !DROPPED_VARIABLES.contains(&name.as_str()) && !name.starts_with(DROPPED_PREFIX)
        })
        .collect()
}

/// The settings of a plan run, for `--settings`: they apply to this run
/// only, and the program checks every key (an unknown one fails the run
/// before it starts), so none can be silently ignored.
pub fn run_settings() -> Value {
    let deny: Vec<String> = DENIED_ACTIONS
        .iter()
        .map(|action| format!("{action}(*)"))
        .collect();
    serde_json::json!({
        "agentMode": "",
        "toolPermission": STRICT,
        "useG1Credits": false,
        "disableSlashCommands": true,
        "permissions": { "deny": deny },
    })
}

/// The arguments of a plan run, in order. Nothing the user wrote is among
/// them: the request goes on standard input, the settings in `settings`.
pub fn plan_arguments(slug: &str, settings: &Path) -> Vec<OsString> {
    plan_arguments_with(slug, settings, None)
}

/// [`plan_arguments`], with the file of a JSON answer's schema when the
/// request asks for one (`--json-schema <file>`, #578).
pub fn plan_arguments_with(slug: &str, settings: &Path, schema: Option<&Path>) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--disable-slash-commands",
        "--sandbox",
        "--model",
        slug,
    ]
    .into_iter()
    .map(OsString::from)
    .collect();
    if let Some(schema) = schema {
        args.push("--json-schema".into());
        args.push(schema.as_os_str().to_owned());
    }
    args.push("--settings".into());
    args.push(settings.as_os_str().to_owned());
    args
}

/// One user message on standard input, as `--input-format stream-json`
/// takes it: text only.
pub fn user_message(text: &str) -> String {
    serde_json::json!({ "event": "user", "message": { "content": text } }).to_string()
}

/// What `agy models` prints, read as slugs: on each line, the words that
/// look like one (lower-case letters, digits, dots and dashes, with a
/// dash and a digit, starting with a letter).
pub fn read_models(text: &str) -> AntigravityModels {
    let mut slugs: Vec<String> = Vec::new();
    for word in text.split(|c: char| c.is_whitespace() || matches!(c, ',' | '(' | ')' | '"')) {
        let word = word.trim_matches(|c: char| matches!(c, '*' | '`' | ':' | '•' | '-'));
        let looks = word.len() > 3
            && word.starts_with(|c: char| c.is_ascii_lowercase())
            && word.contains('-')
            && word.chars().any(|c| c.is_ascii_digit())
            && word
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-'));
        if looks && !slugs.iter().any(|known| known == word) {
            slugs.push(word.to_owned());
        }
    }
    AntigravityModels { slugs }
}

/// What `agy usage --json` prints, read as buckets: every object that
/// carries `remaining_fraction`, `remaining_amount` or a reset time, named
/// by the first of its name fields. The program's pages do not describe
/// the shape, so nothing else is assumed of it.
pub fn read_quota(text: &str) -> Result<AntigravityQuota, AntigravityFailure> {
    let value: Value = serde_json::from_str(text.trim()).map_err(|error| {
        AntigravityFailure::new(Kind::NotAntigravity, format!("usage: {error}"))
    })?;
    let mut buckets = Vec::new();
    collect_buckets(&value, &mut buckets);
    Ok(AntigravityQuota { buckets })
}

const NAME_FIELDS: [&str; 7] = [
    "display_name",
    "displayName",
    "label",
    "name",
    "model",
    "model_id",
    "id",
];
const RESET_FIELDS: [&str; 4] = ["reset_time", "resetTime", "resets_at", "reset_at"];

fn collect_buckets(value: &Value, buckets: &mut Vec<QuotaBucket>) {
    match value {
        Value::Array(items) => items.iter().for_each(|item| collect_buckets(item, buckets)),
        Value::Object(fields) => {
            let fraction = fields
                .get("remaining_fraction")
                .or_else(|| fields.get("remainingFraction"))
                .and_then(Value::as_f64);
            let resets_at = RESET_FIELDS
                .iter()
                .find_map(|name| fields.get(*name))
                .and_then(read_time);
            let counted = fields.contains_key("remaining_amount");
            if fraction.is_some() || resets_at.is_some() || counted {
                let name = NAME_FIELDS
                    .iter()
                    .find_map(|name| fields.get(*name).and_then(Value::as_str))
                    .unwrap_or_default()
                    .to_owned();
                buckets.push(QuotaBucket {
                    name,
                    remaining_percent: fraction
                        .filter(|fraction| fraction.is_finite())
                        .map(|fraction| (fraction.clamp(0.0, 1.0) * 100.0).round() as u8),
                    resets_at,
                });
            } else {
                fields
                    .values()
                    .for_each(|field| collect_buckets(field, buckets));
            }
        }
        _ => {}
    }
}

/// A time as text (RFC 3339) or as seconds since 1970.
fn read_time(value: &Value) -> Option<SystemTime> {
    match value {
        Value::String(text) => humantime::parse_rfc3339_weak(text.trim_end_matches('Z'))
            .ok()
            .or_else(|| humantime::parse_rfc3339(text).ok()),
        Value::Number(number) => number
            .as_u64()
            .filter(|seconds| *seconds > 0)
            .map(|seconds| SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)),
        _ => None,
    }
}

/// The program's `settings.json`, as far as who pays: a file that is not
/// there is every default; one that cannot be read as JSON is a failure,
/// so a payer never goes unseen.
pub fn read_settings(text: &str) -> Result<AntigravitySettings, AntigravityFailure> {
    let text = text.trim_start_matches('\u{feff}');
    if text.trim().is_empty() {
        return Ok(AntigravitySettings::default());
    }
    let value: Value = serde_json::from_str(text)
        .map_err(|error| AntigravityFailure::new(Kind::Failed, format!("settings: {error}")))?;
    Ok(AntigravitySettings {
        ai_credits_on: value
            .get("useG1Credits")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        // Any value but an empty one moves the requests elsewhere, as far
        // as Bardo can tell: one it cannot read as text is named as given.
        model_provider: match value.get("modelProvider") {
            None | Some(Value::Null) => None,
            Some(Value::String(name)) if name.trim().is_empty() => None,
            Some(Value::String(name)) => Some(name.clone()),
            Some(other) => Some(other.to_string()),
        },
        cloud_project: value.get("gcp").is_some_and(|gcp| !gcp.is_null()),
    })
}

/// Whether a tool step's error says the tool was refused, not that it
/// ran and failed.
fn is_refusal(error: &Value) -> bool {
    let said = match error {
        Value::Null => return false,
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
    .to_ascii_lowercase();
    ["denied", "permission", "not allowed", "refused", "rejected"]
        .iter()
        .any(|word| said.contains(word))
}

/// The kind of a failure from what the program said in its `error`, or
/// on standard error.
pub fn failure_kind(said: &str) -> Kind {
    let said = said.to_ascii_lowercase();
    if said.contains("authentication") || said.contains("sign in") || said.contains("log in") {
        Kind::NotSignedIn
    } else if said.contains("quota")
        || said.contains("resource_exhausted")
        || said.contains("rate limit")
        || said.contains("rate_limit")
    {
        Kind::LimitReached
    } else if said.contains("model")
        && !said.contains("unavailable")
        && !said.contains("overloaded")
        && (said.contains("unknown")
            || said.contains("available models")
            || said.contains("not available")
            || said.contains("not found"))
    {
        Kind::ModelMissing
    } else {
        Kind::Failed
    }
}

/// Whether a limit the program named is a short rate limit (too many
/// requests in a short time), which passes by itself, rather than the
/// plan's quota: it never moves a request to the key (#578).
pub fn rate_limited(said: &str) -> bool {
    let said = said.to_ascii_lowercase();
    !said.contains("quota")
        && (said.contains("rate limit")
            || said.contains("rate_limit")
            || said.contains("per minute")
            || said.contains("too many requests")
            || said.contains("resource_exhausted"))
}

/// A limit refused before any of the answer was written: the plan's quota
/// (which a switch may move), or a rate limit (which never moves).
fn refused_for_limit(detail: &str, model: &str) -> ProviderFailure {
    let reason = if rate_limited(detail) {
        LimitReason::RateLimit
    } else {
        LimitReason::PlanLimit { resets_at: None }
    };
    run_failure(Fails::LimitReached, detail, None, model).limited(reason)
}

/// A run's events as read, line by line, from standard output.
#[derive(Debug, Default)]
pub struct RunEvents {
    /// The `init` event's permission mode, once it came.
    pub permission_mode: Option<String>,
    /// The tools it listed.
    pub tools: Vec<String>,
    /// The run's conversation, once an event named it.
    pub conversation: Option<String>,
    /// The answer as it was written.
    pub text: String,
    /// The `result` event's status and error, once it came.
    pub result: Option<(String, Option<String>)>,
    /// A tool step that ran without being denied.
    pub tool_ran: Option<String>,
    /// The `result` event's whole answer, when it carried one: the last
    /// turn's, where `text` holds every turn's.
    pub response: Option<String>,
    /// The `result` event's `structured_output`, for a JSON request.
    pub structured: Option<Value>,
    /// The tokens the `result` event counted.
    pub usage: Option<TokenUsage>,
    /// Why the answer ended (`finished_reason`), when the result says.
    pub finished: Option<String>,
}

impl RunEvents {
    /// Reads one line of output. A line that is not an event is skipped.
    pub fn read(&mut self, line: &str) {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let Some(event) = value
            .get("event")
            .or_else(|| value.get("type"))
            .and_then(Value::as_str)
        else {
            return;
        };
        // The payload is the event's own object when it has one
        // (`{"event":"result","result":{..}}`), or the line itself.
        let payload = value
            .get(event)
            .filter(|payload| payload.is_object())
            .unwrap_or(&value);
        if let Some(id) = payload
            .get("conversation_id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
        {
            self.conversation = Some(id.to_owned());
        }
        match event {
            "init" => {
                self.permission_mode = Some(
                    payload
                        .get("permission_mode")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                );
                self.tools = payload
                    .get("tools")
                    .and_then(Value::as_array)
                    .map(|tools| {
                        tools
                            .iter()
                            .filter_map(|tool| {
                                tool.as_str()
                                    .or_else(|| tool.get("name").and_then(Value::as_str))
                                    .map(str::to_owned)
                            })
                            .collect()
                    })
                    .unwrap_or_default();
            }
            "step_update" => {
                if let Some(delta) = payload.get("text_delta").and_then(Value::as_str) {
                    self.text.push_str(delta);
                }
                let is_tool = payload.get("step_type").and_then(Value::as_str) == Some("tool");
                let done = payload.get("state").and_then(Value::as_str) == Some("DONE");
                let denied = payload
                    .get("tool_info")
                    .and_then(|info| info.get("error"))
                    .is_some_and(is_refusal);
                // A tool that ran and then failed still ran: only a
                // refusal counts as denied.
                if is_tool && done && !denied && self.tool_ran.is_none() {
                    let name = payload
                        .get("tool_name")
                        .and_then(Value::as_str)
                        .or_else(|| {
                            payload
                                .get("tool_info")
                                .and_then(|info| info.get("name"))
                                .and_then(Value::as_str)
                        })
                        .unwrap_or("a tool");
                    self.tool_ran = Some(name.to_owned());
                }
            }
            "result" => {
                let status = payload
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let error = payload
                    .get("error")
                    .and_then(Value::as_str)
                    .filter(|error| !error.is_empty())
                    .map(str::to_owned);
                if let Some(response) = payload
                    .get("response")
                    .and_then(Value::as_str)
                    .filter(|response| !response.is_empty())
                {
                    if self.text.is_empty() {
                        self.text = response.to_owned();
                    }
                    self.response = Some(response.to_owned());
                }
                self.structured = payload
                    .get("structured_output")
                    .filter(|value| !value.is_null())
                    .cloned();
                self.usage = payload.get("usage").map(read_usage);
                self.finished = payload
                    .get("finished_reason")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                self.result = Some((status, error));
            }
            _ => {}
        }
    }

    /// Whether the `init` event showed every tool denied.
    pub fn tools_denied(&self) -> Option<bool> {
        self.permission_mode
            .as_deref()
            .map(|mode| mode.eq_ignore_ascii_case(STRICT))
    }
}

/// A run's token count: every token sent (the program's own prompt
/// included, with what it read back from the cache apart), and every token
/// written, thinking included, as Gemini bills it.
fn read_usage(usage: &Value) -> TokenUsage {
    let count = |name: &str| usage.get(name).and_then(Value::as_u64).unwrap_or(0);
    let input = count("input_tokens");
    TokenUsage {
        input_tokens: input,
        cached_input_tokens: count("cache_read_tokens").min(input),
        output_tokens: count("output_tokens").saturating_add(count("thinking_tokens")),
    }
}

fn from_launcher(failure: ClaudeCodeFailure) -> AntigravityFailure {
    let kind = match failure.kind {
        ClaudeCodeFailureKind::Missing => Kind::Missing,
        ClaudeCodeFailureKind::NotClaudeCode => Kind::NotAntigravity,
        _ => Kind::Unreachable,
    };
    AntigravityFailure::new(kind, failure.detail)
}

/// A run's own folders, removed when it ends: `work`, empty, where the
/// program runs, and beside it the run's settings file.
struct RunFolder {
    root: PathBuf,
}

impl RunFolder {
    fn new(under: &Path) -> Result<Self, AntigravityFailure> {
        let root = under.join(uuid::Uuid::new_v4().simple().to_string());
        std::fs::create_dir_all(root.join("work"))
            .map_err(|error| AntigravityFailure::new(Kind::Unreachable, error.to_string()))?;
        Ok(Self { root })
    }

    fn work(&self) -> PathBuf {
        self.root.join("work")
    }

    fn write_schema(&self, schema: &str) -> Result<PathBuf, AntigravityFailure> {
        let path = self.root.join("schema.json");
        std::fs::write(&path, schema)
            .map_err(|error| AntigravityFailure::new(Kind::Unreachable, error.to_string()))?;
        Ok(path)
    }

    fn write_settings(&self) -> Result<PathBuf, AntigravityFailure> {
        let path = self.root.join("settings.json");
        std::fs::write(&path, run_settings().to_string())
            .map_err(|error| AntigravityFailure::new(Kind::Unreachable, error.to_string()))?;
        Ok(path)
    }
}

impl Drop for RunFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Runs `program` with `args` and no input, and gives its exit code, what
/// it printed and what it printed on standard error once it ends.
fn ask(
    program: &Path,
    args: &[&str],
    folder: &Path,
    limit: Duration,
) -> Result<(Option<i32>, String, String), AntigravityFailure> {
    let args: Vec<OsString> = args.iter().map(OsString::from).collect();
    let environment = plan_environment(std::env::vars_os());
    let mut running = Running::start(program, &args, folder, environment).map_err(from_launcher)?;
    drop(running.stdin());
    let (lines, errors) = running.output();
    let Some(status) = running.wait(limit) else {
        return Err(AntigravityFailure::new(
            Kind::Unreachable,
            "no answer in time",
        ));
    };
    let mut text = String::new();
    let until = Instant::now() + Duration::from_secs(2);
    while let Ok(line) = lines.recv_timeout(until.saturating_duration_since(Instant::now())) {
        text.push_str(&line);
        text.push('\n');
    }
    let said = errors
        .recv_timeout(Duration::from_secs(2))
        .unwrap_or_default();
    Ok((status.code(), text, said))
}

/// One tiny plan run of `slug`, read to its end.
pub fn tiny_run_from(
    inherited: Vec<(OsString, OsString)>,
    program: &Path,
    runs_under: &Path,
    slug: &str,
    init_wait: Duration,
    limit: Duration,
) -> Result<TinyRunReport, AntigravityFailure> {
    let folder = RunFolder::new(runs_under)?;
    let settings = folder.write_settings()?;
    let args = plan_arguments(slug, &settings);
    let mut running = Running::start(program, &args, &folder.work(), plan_environment(inherited))
        .map_err(from_launcher)?;
    let mut stdin = running.stdin();
    let (lines, errors) = running.output();
    let started = Instant::now();
    let mut events = RunEvents::default();
    let mut written = false;
    let mut init_before_input = false;
    let said = |errors: &std::sync::mpsc::Receiver<String>| {
        errors
            .recv_timeout(Duration::from_millis(500))
            .unwrap_or_default()
    };
    loop {
        let waited = started.elapsed();
        if waited >= limit {
            return Err(AntigravityFailure::new(
                Kind::Unreachable,
                "no answer in time",
            ));
        }
        // Until the message is written, wait for `init` only so long.
        let wait = if written {
            limit - waited
        } else {
            init_wait.saturating_sub(waited)
        };
        match lines.recv_timeout(wait) {
            Ok(line) => {
                events.read(&line);
                if let Some(tool) = &events.tool_ran {
                    return Err(AntigravityFailure::new(
                        Kind::ToolsNotDenied,
                        format!("a tool ran: {tool}"),
                    ));
                }
                if events.tools_denied() == Some(false) {
                    return Err(AntigravityFailure::new(
                        Kind::ToolsNotDenied,
                        format!(
                            "permission mode {}",
                            events.permission_mode.as_deref().unwrap_or_default()
                        ),
                    ));
                }
                if let Some((status, error)) = events.result.clone() {
                    if events.tools_denied() != Some(true) && status.eq_ignore_ascii_case("SUCCESS")
                    {
                        // An answer from a run that never showed its tools
                        // denied proves nothing.
                        return Err(AntigravityFailure::new(
                            Kind::ToolsNotDenied,
                            "no init event before the result",
                        ));
                    }
                    if status.eq_ignore_ascii_case("SUCCESS") && !events.text.trim().is_empty() {
                        return Ok(TinyRunReport {
                            init_before_input,
                            tools: events.tools,
                            conversation: events.conversation,
                        });
                    }
                    let stderr = said(&errors);
                    let detail = error.unwrap_or_else(|| format!("status {status}"));
                    let kind = match failure_kind(&detail) {
                        Kind::Failed => failure_kind(&stderr),
                        kind => kind,
                    };
                    return Err(AntigravityFailure::new(
                        kind,
                        format!("{detail} {}", stderr.trim()),
                    ));
                }
                if !written && events.tools_denied() == Some(true) {
                    init_before_input = true;
                    write_once(&mut stdin, &mut written)?;
                }
            }
            Err(RecvTimeoutError::Timeout) if !written => {
                // No `init` yet: the program may send it only once a
                // message arrives. The tiny message says nothing of the
                // user's, and nothing is trusted before `init` shows the
                // tools denied.
                write_once(&mut stdin, &mut written)?;
            }
            Err(RecvTimeoutError::Timeout) => {
                return Err(AntigravityFailure::new(
                    Kind::Unreachable,
                    "no answer in time",
                ));
            }
            Err(RecvTimeoutError::Disconnected) => {
                let _ = running.wait(Duration::from_secs(2));
                let stderr = said(&errors);
                let kind = match failure_kind(&stderr) {
                    Kind::Failed => Kind::Unreachable,
                    kind => kind,
                };
                return Err(AntigravityFailure::new(
                    kind,
                    format!("ended without a result: {}", stderr.trim()),
                ));
            }
        }
    }
}

/// Writes the tiny message and closes standard input, which ends the
/// session once it is answered.
fn write_once(
    stdin: &mut Option<std::process::ChildStdin>,
    written: &mut bool,
) -> Result<(), AntigravityFailure> {
    if let Some(mut input) = stdin.take() {
        writeln!(input, "{}", user_message(TINY_PROMPT))
            .and_then(|()| input.flush())
            .map_err(|error| AntigravityFailure::new(Kind::Unreachable, error.to_string()))?;
    }
    *written = true;
    Ok(())
}

/// How long a plan run may say nothing once its request is written, as
/// long as a Claude plan run may (#578).
pub const IDLE_LIMIT: Duration = crate::claude_code::IDLE_LIMIT;

/// What heads every request on the plan: the program has no flag for
/// Bardo's own instructions, so they travel in the one user message, and
/// the run is told it has no tools to reach for (each is refused anyway).
pub const REQUEST_HEAD: &str =
    "Answer in this one reply, from what is written below. Use no tools: none is available.";

/// The one user message a request is written as: [`REQUEST_HEAD`], the
/// request's instructions, then its task.
pub fn request_message(request: &TextRequest) -> String {
    let mut text = String::from(REQUEST_HEAD);
    if !request.instructions.trim().is_empty() {
        text.push_str("\n\n");
        text.push_str(request.instructions.trim_end());
    }
    text.push_str("\n\n");
    text.push_str(&request.prompt);
    user_message(&text)
}

/// How a text run on the plan is set up and watched.
pub struct TextRun<'a> {
    /// The environment the run starts from (minus what moves who pays).
    pub inherited: Vec<(OsString, OsString)>,
    pub program: &'a Path,
    pub runs_under: &'a Path,
    /// At most two plan runs at a time.
    pub limiter: &'a RunLimiter,
    /// The slug the run is given (`gemini-4-neon-medium`).
    pub slug: &'a str,
    /// The Gemini model the slug is of, which the answer is recorded under.
    pub model: &'a str,
    /// How long the run may say nothing once its request is written.
    pub idle: Duration,
    /// How long it is given to show its `init` event before its request.
    pub init_wait: Duration,
}

/// What a text run that did not answer means, in the words the API route
/// uses: before the request was written nothing was used; after it, the
/// plan may have counted it.
fn run_failure(
    kind: Fails,
    detail: impl std::fmt::Display,
    usage: Option<TokenUsage>,
    model: &str,
) -> ProviderFailure {
    let failure =
        ProviderFailure::new(kind, format!("Google AI plan: {detail}")).by(Provider::GooglePlan);
    match usage {
        Some(usage) if usage != TokenUsage::default() => {
            failure.billed(model.to_owned(), usage.into())
        }
        _ => failure,
    }
}

/// Writes `request` on the plan (#578): refused at once with pictures
/// (text only), else one run of `run.slug` once a turn is free, whose
/// request is written only after its `init` event shows every tool
/// denied. The answer is the result's (its `structured_output` for JSON),
/// recorded under `run.model` with the tokens the result counted.
pub fn write_text(
    run: TextRun<'_>,
    request: &TextRequest,
    stop: &Stop,
) -> Result<GeneratedText, ProviderFailure> {
    let model = run.model;
    let unsent = |kind: Fails, detail: &str| run_failure(kind, detail, None, model);
    if !request.images.is_empty() {
        // The plan's standard input takes text only: nothing runs, and the
        // request may go to the key as after a plan limit.
        return Err(unsent(
            Fails::LimitReached,
            "the plan takes text only, and this request carries pictures; nothing was sent",
        )
        .limited(LimitReason::PlanCannotTake));
    }
    let Some(_turn) = run.limiter.turn(stop) else {
        return Err(unsent(Fails::Unreachable, crate::http::GIVEN_UP_UNSENT));
    };
    let setup = |failure: AntigravityFailure| unsent(Fails::Unreachable, &failure.detail);
    let folder = RunFolder::new(run.runs_under).map_err(setup)?;
    let settings = folder.write_settings().map_err(setup)?;
    let schema = match &request.format {
        TextFormat::Json { schema } => Some(folder.write_schema(schema).map_err(setup)?),
        TextFormat::Prose => None,
    };
    let args = plan_arguments_with(run.slug, &settings, schema.as_deref());
    let mut running = Running::start(
        run.program,
        &args,
        &folder.work(),
        plan_environment(run.inherited),
    )
    .map_err(|failure| {
        let failure = from_launcher(failure);
        unsent(
            match failure.kind {
                Kind::Missing | Kind::NotAntigravity => Fails::NotAllowed,
                _ => Fails::Unreachable,
            },
            &failure.detail,
        )
    })?;
    let mut stdin = running.stdin();
    let (lines, errors) = running.output();
    let started = Instant::now();
    let mut events = RunEvents::default();
    let said = |errors: &std::sync::mpsc::Receiver<String>| {
        errors
            .recv_timeout(Duration::from_millis(500))
            .unwrap_or_default()
    };

    // Nothing of the user's goes in before the run shows every tool
    // denied (a run that shows it only once a message arrives is never
    // given the request: the check says so on the card).
    while events.tools_denied().is_none() {
        // The wait is for `init`, however much else the run prints.
        if started.elapsed() >= run.init_wait {
            running.end();
            return Err(unsent(
                Fails::NotAllowed,
                "the run did not show its tools denied before the request, so nothing was sent",
            ));
        }
        let wait = run
            .init_wait
            .saturating_sub(started.elapsed())
            .min(STOP_POLL);
        match lines.recv_timeout(wait) {
            Ok(line) => {
                events.read(&line);
                if let Some((status, error)) = events.result.clone() {
                    // It ended before its request (not signed in, an
                    // unknown model): nothing was used.
                    let stderr = said(&errors);
                    let detail = error.unwrap_or_else(|| format!("status {status}"));
                    return Err(before_request(&detail, &stderr, model, run.slug));
                }
            }
            Err(RecvTimeoutError::Timeout) if stop.asked() => {
                running.end();
                return Err(unsent(Fails::Unreachable, crate::http::GIVEN_UP_UNSENT));
            }
            Err(RecvTimeoutError::Timeout) if started.elapsed() >= run.init_wait => {
                running.end();
                return Err(unsent(
                    Fails::NotAllowed,
                    "the run did not show its tools denied before the request, so nothing was sent",
                ));
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                let _ = running.wait(Duration::from_secs(2));
                let stderr = said(&errors);
                return Err(before_request(
                    "ended before it showed its tools",
                    &stderr,
                    model,
                    run.slug,
                ));
            }
        }
    }
    if events.tools_denied() == Some(false) {
        running.end();
        return Err(unsent(
            Fails::NotAllowed,
            &format!(
                "the run's tools were not denied (permission mode {}), so nothing was sent; check the plan in Settings › Keys and plans",
                events.permission_mode.as_deref().unwrap_or_default()
            ),
        ));
    }
    if stop.asked() {
        running.end();
        return Err(unsent(Fails::Unreachable, crate::http::GIVEN_UP_UNSENT));
    }
    let Some(mut input) = stdin.take() else {
        return Err(unsent(Fails::Unreachable, "no standard input"));
    };
    let written = writeln!(input, "{}", request_message(request)).and_then(|()| input.flush());
    // Closing standard input ends the session once it is answered.
    drop(input);
    if let Err(error) = written {
        running.end();
        return Err(run_failure(Fails::AnswerLost, error, None, model));
    }
    let mut heard = Instant::now();
    while events.result.is_none() {
        match lines.recv_timeout(STOP_POLL) {
            Ok(line) => {
                heard = Instant::now();
                events.read(&line);
                if let Some(tool) = &events.tool_ran {
                    // A tool ran although every one was denied: the run is
                    // ended at once and the plan is not trusted again until
                    // it is checked.
                    running.end();
                    return Err(run_failure(
                        Fails::NotAllowed,
                        format!(
                            "a tool ran ({tool}), so the run was ended; check the plan in Settings › Keys and plans"
                        ),
                        events.usage,
                        model,
                    ));
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if stop.asked() {
                    running.end();
                    return Err(run_failure(
                        Fails::AnswerLost,
                        "given up while the plan was writing",
                        events.usage,
                        model,
                    ));
                }
                if heard.elapsed() >= run.idle {
                    running.end();
                    return Err(run_failure(
                        Fails::AnswerLost,
                        format!("said nothing for {} s", run.idle.as_secs()),
                        events.usage,
                        model,
                    ));
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = running.wait(Duration::from_secs(5));
    let stderr = said(&errors);
    let Some((result, error)) = events.result.clone() else {
        // Ended with no result after its request went in.
        return Err(run_failure(
            Fails::AnswerLost,
            format!("ended without a result ({status:?}): {}", stderr.trim()),
            events.usage,
            model,
        ));
    };
    if !result.eq_ignore_ascii_case("SUCCESS") {
        let detail = error.unwrap_or_else(|| format!("status {result}"));
        let kind = match failure_kind(&detail) {
            Kind::Failed => failure_kind(&stderr),
            kind => kind,
        };
        let detail = format!("{detail} {}", stderr.trim());
        return Err(match kind {
            // Refused before any of the answer was written: a plan limit,
            // which a switch may move.
            Kind::LimitReached if events.text.is_empty() => refused_for_limit(detail.trim(), model),
            // Once the answer began, it is a lost answer, never sent again.
            Kind::LimitReached => run_failure(
                Fails::AnswerLost,
                format!("{} (after the answer began)", detail.trim()),
                events.usage,
                model,
            ),
            _ => written_failure(kind, detail.trim(), events.usage, model, run.slug),
        });
    }
    read_answer(events, request, model)
}

/// A run that ended before its request was written: nothing was used.
fn before_request(detail: &str, stderr: &str, model: &str, slug: &str) -> ProviderFailure {
    let kind = match failure_kind(detail) {
        Kind::Failed => failure_kind(stderr),
        kind => kind,
    };
    let detail = format!("{detail} {}", stderr.trim());
    match kind {
        Kind::LimitReached => refused_for_limit(detail.trim(), model),
        Kind::NotSignedIn => run_failure(
            Fails::NotAllowed,
            "the Antigravity command line is not signed in: open a terminal, run agy and sign in there",
            None,
            model,
        ),
        Kind::ModelMissing => run_failure(
            Fails::NotAllowed,
            format!("the plan does not offer {slug}"),
            None,
            model,
        ),
        _ => run_failure(Fails::Unreachable, detail.trim(), None, model),
    }
}

/// A run that answered with an error after its request was written.
fn written_failure(
    kind: Kind,
    detail: &str,
    usage: Option<TokenUsage>,
    model: &str,
    slug: &str,
) -> ProviderFailure {
    match kind {
        Kind::NotSignedIn => run_failure(
            Fails::NotAllowed,
            "the Antigravity command line is not signed in: open a terminal, run agy and sign in there",
            usage,
            model,
        ),
        Kind::ModelMissing => run_failure(
            Fails::NotAllowed,
            format!("the plan does not offer {slug}"),
            usage,
            model,
        ),
        // An error Bardo does not tell apart, read as the API route reads
        // an answer it cannot use.
        _ => run_failure(Fails::Unexpected, detail, usage, model),
    }
}

/// The answer of a run that ended with a result: a JSON request's is its
/// `structured_output`; one without it, one cut at the token limit, or
/// an empty one fails as an answer Bardo cannot read, with what it used.
fn read_answer(
    events: RunEvents,
    request: &TextRequest,
    model: &str,
) -> Result<GeneratedText, ProviderFailure> {
    let usage = events.usage.unwrap_or_default();
    let unreadable = |detail: &str| run_failure(Fails::Unexpected, detail, events.usage, model);
    if matches!(
        events.finished.as_deref(),
        Some("max_tokens" | "length" | "MAX_TOKENS")
    ) {
        return Err(unreadable("the answer was cut at the token limit"));
    }
    let text = match &request.format {
        TextFormat::Json { .. } => match &events.structured {
            Some(value) => value.to_string(),
            None => return Err(unreadable("the answer has no structured output")),
        },
        TextFormat::Prose => events.response.clone().unwrap_or(events.text.clone()),
    };
    if text.trim().is_empty() {
        return Err(unreadable("the answer has no text"));
    }
    Ok(GeneratedText {
        text,
        model: model.to_owned(),
        usage,
        provider: Provider::GooglePlan,
    })
}

/// How often a waiting run looks at `stop`.
const STOP_POLL: Duration = crate::idle::STOP_POLL;

/// The user's Antigravity command line, as found on this computer.
pub struct LocalAntigravity {
    /// Where the runs' folders go (under the data home).
    runs_under: PathBuf,
    /// At most two plan runs at a time, the check's included.
    limiter: RunLimiter,
    /// The user's home, where the program keeps its settings.
    home: Option<PathBuf>,
}

impl LocalAntigravity {
    /// Runs go under `runs_under`; what an earlier session left there is
    /// removed now. The settings are read under `home`.
    pub fn new(runs_under: PathBuf, home: Option<PathBuf>) -> Self {
        if let Ok(entries) = std::fs::read_dir(&runs_under) {
            for entry in entries.flatten() {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
        Self {
            runs_under,
            limiter: RunLimiter::default(),
            home,
        }
    }

    /// This computer's home.
    pub fn home() -> Option<PathBuf> {
        std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
    }

    fn ask_in(&self) -> Result<RunFolder, AntigravityFailure> {
        RunFolder::new(&self.runs_under)
    }

    /// Asks `program` with `args`; a run that exits with an error fails
    /// with what it said.
    fn ask_ok(&self, program: &Path, args: &[&str]) -> Result<String, AntigravityFailure> {
        let folder = self.ask_in()?;
        let (code, text, said) = ask(program, args, &folder.work(), ASK_TIMEOUT)?;
        if code == Some(0) {
            Ok(text)
        } else {
            let detail = format!("{} {}", text.trim(), said.trim());
            Err(AntigravityFailure::new(failure_kind(&detail), detail))
        }
    }
}

impl Antigravity for LocalAntigravity {
    fn find(&self) -> Vec<PathBuf> {
        find_installations(
            std::env::var_os("PATH").as_deref(),
            installer_folder().as_deref(),
        )
    }

    fn version(&self, program: &Path) -> Result<AntigravityVersion, AntigravityFailure> {
        let folder = self.ask_in()?;
        let (_, text, _) = ask(program, &["--version"], &folder.work(), ASK_TIMEOUT)?;
        AntigravityVersion::parse(&text).ok_or_else(|| {
            AntigravityFailure::new(
                Kind::NotAntigravity,
                text.chars().take(200).collect::<String>(),
            )
        })
    }

    fn signed_in(&self, program: &Path) -> Result<bool, AntigravityFailure> {
        let folder = self.ask_in()?;
        // 0 when signed in, 1 otherwise; anything else is not an answer.
        match ask(program, &["login", "--status"], &folder.work(), ASK_TIMEOUT)? {
            (Some(0), _, _) => Ok(true),
            (Some(1), _, _) => Ok(false),
            (code, text, said) => Err(AntigravityFailure::new(
                Kind::NotAntigravity,
                format!(
                    "login --status exited {code:?}: {} {}",
                    text.trim(),
                    said.trim()
                ),
            )),
        }
    }

    fn settings(&self) -> Result<AntigravitySettings, AntigravityFailure> {
        let Some(home) = &self.home else {
            return Ok(AntigravitySettings::default());
        };
        match std::fs::read_to_string(settings_file(home)) {
            Ok(text) => read_settings(&text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Ok(AntigravitySettings::default())
            }
            Err(error) => Err(AntigravityFailure::new(Kind::Failed, error.to_string())),
        }
    }

    fn models(&self, program: &Path) -> Result<AntigravityModels, AntigravityFailure> {
        self.ask_ok(program, &["models"])
            .map(|text| read_models(&text))
    }

    fn quota(&self, program: &Path) -> Result<AntigravityQuota, AntigravityFailure> {
        self.ask_ok(program, &["usage", "--json"])
            .and_then(|text| read_quota(&text))
    }

    fn tiny_run(&self, program: &Path, slug: &str) -> Result<TinyRunReport, AntigravityFailure> {
        self.tiny_run_until(program, slug, &Stop::never())
    }

    fn tiny_run_until(
        &self,
        program: &Path,
        slug: &str,
        stop: &Stop,
    ) -> Result<TinyRunReport, AntigravityFailure> {
        let Some(_turn) = self.limiter.turn(stop) else {
            return Err(AntigravityFailure::new(
                Kind::Unreachable,
                crate::http::GIVEN_UP_UNSENT,
            ));
        };
        tiny_run_from(
            std::env::vars_os().collect(),
            program,
            &self.runs_under,
            slug,
            INIT_WAIT,
            TINY_RUN_TIMEOUT,
        )
    }

    fn write(
        &self,
        program: &Path,
        slug: &str,
        model: &str,
        request: &TextRequest,
        stop: &Stop,
    ) -> Result<GeneratedText, ProviderFailure> {
        write_text(
            TextRun {
                inherited: std::env::vars_os().collect(),
                program,
                runs_under: &self.runs_under,
                limiter: &self.limiter,
                slug,
                model,
                idle: IDLE_LIMIT,
                init_wait: INIT_WAIT,
            },
            request,
            stop,
        )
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
    fn a_plan_run_drops_every_key_and_cloud_switch() {
        let kept = plan_environment(vars(&[
            ("PATH", "/bin"),
            ("HOME", "/home/u"),
            ("gemini_api_key", "k"),
            ("GOOGLE_API_KEY", "k"),
            ("GOOGLE_APPLICATION_CREDENTIALS", "/c.json"),
            ("GOOGLE_CLOUD_PROJECT", "p"),
            ("GOOGLE_GENAI_USE_VERTEXAI", "1"),
            ("AGY_ADC_AUTH", "1"),
            ("AGY_ADC_SOMETHING_LATER", "1"),
            ("AGY_CLI_GRAPHICS", "off"),
        ]));
        let names: Vec<String> = kept
            .iter()
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["PATH", "HOME", "AGY_CLI_GRAPHICS"]);
    }

    #[test]
    fn the_run_settings_deny_every_tool_and_pin_the_mode() {
        let settings = run_settings();
        assert_eq!(settings["toolPermission"], "strict");
        assert_eq!(settings["agentMode"], "");
        assert_eq!(settings["useG1Credits"], false);
        let deny: Vec<&str> = settings["permissions"]["deny"]
            .as_array()
            .unwrap()
            .iter()
            .map(|rule| rule.as_str().unwrap())
            .collect();
        assert_eq!(
            deny,
            [
                "read_file(*)",
                "write_file(*)",
                "read_url(*)",
                "execute_url(*)",
                "download_url(*)",
                "command(*)",
                "mcp(*)"
            ]
        );
    }

    #[test]
    fn the_arguments_carry_no_text_and_never_skip_permissions() {
        let args = plan_arguments("gemini-4-neon-low", Path::new("/runs/x/settings.json"));
        let args: Vec<String> = args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            [
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--disable-slash-commands",
                "--sandbox",
                "--model",
                "gemini-4-neon-low",
                "--settings",
                "/runs/x/settings.json"
            ]
        );
        assert!(!args.iter().any(|arg| arg.contains("dangerously")));
        assert!(!args.iter().any(|arg| arg == "-p" || arg == "--mode"));
    }

    #[test]
    fn the_message_is_one_text_event() {
        let value: Value = serde_json::from_str(&user_message("hi \"there\"")).unwrap();
        assert_eq!(value["event"], "user");
        assert_eq!(value["message"]["content"], "hi \"there\"");
    }

    #[test]
    fn models_are_read_as_slugs() {
        let text = "Fetching available models...\nAvailable models:\n  gemini-4-neon-high  Gemini 4 Neon (High)\n  * gemini-4-neon-low\n  gemini-3.5-flash-extra-low, claude-opus-5-5-max\nUse --model <slug>.\n";
        assert_eq!(
            read_models(text).slugs,
            [
                "gemini-4-neon-high",
                "gemini-4-neon-low",
                "gemini-3.5-flash-extra-low",
                "claude-opus-5-5-max"
            ]
        );
        assert!(read_models("Error: Please sign in").slugs.is_empty());
    }

    #[test]
    fn quota_buckets_are_found_wherever_they_are() {
        let quota = read_quota(
            r#"{"plan":"Google AI Pro","groups":[{"name":"Gemini Pro","buckets":[
                {"model":"gemini-4-neon","remaining_fraction":0.25,"reset_time":"2026-12-15T05:00:00Z"},
                {"model":"gemini-3.8-flash","remaining_amount":3}]}]}"#,
        )
        .unwrap();
        assert_eq!(quota.buckets.len(), 2);
        assert_eq!(quota.buckets[0].name, "gemini-4-neon");
        assert_eq!(quota.buckets[0].remaining_percent, Some(25));
        assert_eq!(
            quota.buckets[0].resets_at,
            Some(humantime::parse_rfc3339("2026-12-15T05:00:00Z").unwrap())
        );
        assert_eq!(quota.buckets[1].remaining_percent, None);
        assert!(read_quota("not json").is_err());
        assert!(read_quota("{}").unwrap().buckets.is_empty());
    }

    #[test]
    fn the_settings_are_read_for_who_pays() {
        assert_eq!(read_settings("").unwrap(), AntigravitySettings::default());
        let settings = read_settings(
            "\u{feff}{\"useG1Credits\":true,\"modelProvider\":\"gemini\",\"gcp\":{\"project\":\"p\"},\"theme\":\"dark\"}",
        )
        .unwrap();
        assert!(settings.ai_credits_on);
        assert_eq!(settings.model_provider.as_deref(), Some("gemini"));
        assert!(settings.cloud_project);
        assert!(!read_settings("{\"gcp\":null}").unwrap().cloud_project);
        assert!(read_settings("{broken").is_err());
        // A provider Bardo can't read as text still isn't the plan.
        let odd = read_settings("{\"modelProvider\":{\"name\":\"vertex\"}}").unwrap();
        assert_eq!(odd.payer(), bardo_domain::AntigravityPayer::Key);
        assert_eq!(
            read_settings("{\"modelProvider\":\"\"}")
                .unwrap()
                .model_provider,
            None
        );
    }

    #[test]
    fn failures_are_told_apart_from_what_the_program_said() {
        assert_eq!(
            failure_kind("Error: authentication required. Run 'antigravity' to log in"),
            Kind::NotSignedIn
        );
        assert_eq!(
            failure_kind("authentication failed or timed out"),
            Kind::NotSignedIn
        );
        assert_eq!(
            failure_kind("You have exhausted your quota on this model."),
            Kind::LimitReached
        );
        assert_eq!(
            failure_kind("NON_RETRYABLE_QUOTA_EXCEEDED"),
            Kind::LimitReached
        );
        assert_eq!(
            failure_kind("unknown model \"x\"; available models: a, b"),
            Kind::ModelMissing
        );
        assert_eq!(failure_kind("something broke"), Kind::Failed);
        // A model that is busy is not a model the plan lacks.
        assert_eq!(
            failure_kind("The model is temporarily unavailable."),
            Kind::Failed
        );
        assert_eq!(
            failure_kind("model gemini-4-neon-low is not available"),
            Kind::ModelMissing
        );
        // A short rate limit is told apart from the plan's quota.
        assert!(rate_limited("RESOURCE_EXHAUSTED: rate limit exceeded"));
        assert!(rate_limited("Too many requests per minute"));
        assert!(!rate_limited(
            "You have exhausted your quota on this model."
        ));
        assert!(!rate_limited("RESOURCE_EXHAUSTED: quota exceeded"));
    }

    #[test]
    fn events_are_read_from_their_payload() {
        let mut events = RunEvents::default();
        events.read(r#"{"event":"init","init":{"cwd":"/w","tools":["read_file",{"name":"run_command"}],"permission_mode":"strict"}}"#);
        assert_eq!(events.tools_denied(), Some(true));
        assert_eq!(events.tools, ["read_file", "run_command"]);
        events.read(r#"{"event":"step_update","conversation_id":"c1","step_type":"agent_response","state":"ACTIVE","text_delta":"O"}"#);
        events.read(r#"{"event":"step_update","step_type":"tool","state":"DONE","tool_name":"read_file","tool_info":{"name":"read_file","error":{"type":"denied","message":"no"}}}"#);
        assert_eq!(events.tool_ran, None);
        events.read("not json");
        events.read(r#"{"event":"result","result":{"conversation_id":"c1","status":"SUCCESS","response":"OK"}}"#);
        assert_eq!(events.text, "O");
        assert_eq!(events.conversation.as_deref(), Some("c1"));
        assert_eq!(events.result, Some(("SUCCESS".into(), None)));

        let mut loose = RunEvents::default();
        loose.read(r#"{"event":"init","permission_mode":"request-review","tools":[]}"#);
        assert_eq!(loose.tools_denied(), Some(false));
        loose.read(r#"{"event":"step_update","step_type":"tool","state":"DONE","tool_name":"run_command"}"#);
        assert_eq!(loose.tool_ran.as_deref(), Some("run_command"));
    }

    #[test]
    fn installations_are_found_on_path_then_in_the_installer_folder() {
        let root = std::env::temp_dir().join(format!("bardo-agy-{}", uuid::Uuid::new_v4()));
        let on_path = root.join("path");
        let installer = root.join("installer");
        std::fs::create_dir_all(&on_path).unwrap();
        std::fs::create_dir_all(&installer).unwrap();
        for folder in [&on_path, &installer] {
            std::fs::write(folder.join(PROGRAM_NAMES[0]), "").unwrap();
        }
        let path = std::env::join_paths([on_path.clone(), PathBuf::from("relative")]).unwrap();
        let found = find_installations(Some(&path), Some(&installer));
        assert_eq!(
            found,
            [
                on_path.join(PROGRAM_NAMES[0]),
                installer.join(PROGRAM_NAMES[0])
            ]
        );
        assert_eq!(
            find_installations(Some(&path), Some(&on_path)),
            [on_path.join(PROGRAM_NAMES[0])]
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
