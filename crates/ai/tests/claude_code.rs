//! The user's Claude Code, played by a stand-in `claude` that answers from
//! the scenarios in `fixtures/claude-plan/` (see its README). Nothing here
//! starts the real Claude Code or reaches Anthropic.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

use bardo_ai::LocalClaudeCode;
use bardo_ai::claude_code::{self, PlanRunSettings, TINY_PROMPT};
use bardo_domain::{ClaudeCode, ClaudeCodeFailureKind as Kind, ClaudeCodeVersion, ClaudeSignIn};

/// A folder holding the stand-in under Claude Code's name, one scenario's
/// files beside it, and the runs' folders; removed when dropped.
struct Installed {
    root: PathBuf,
}

impl Installed {
    fn scenario(name: &str) -> Self {
        // Beside the built stand-in, so it is linked, not copied: a copy is
        // open for writing while another test starts a process, and Linux
        // then refuses to run it ("text file busy").
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("bardo-claude-{}", uuid::Uuid::new_v4()));
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let standin = env!("CARGO_BIN_EXE_claude-standin");
        let program = bin.join(program_name());
        if std::fs::hard_link(standin, &program).is_err() {
            std::fs::copy(standin, &program).unwrap();
        }
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/claude-plan")
            .join(name);
        for entry in std::fs::read_dir(fixtures).unwrap() {
            let entry = entry.unwrap();
            std::fs::copy(entry.path(), bin.join(entry.file_name())).unwrap();
        }
        Self { root }
    }

    fn program(&self) -> PathBuf {
        self.root.join("bin").join(program_name())
    }

    fn runs(&self) -> PathBuf {
        self.root.join("runs")
    }

    fn claude(&self) -> LocalClaudeCode {
        LocalClaudeCode::new(self.runs())
    }

    fn log(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.root.join("bin").join("log").join(name)).ok()
    }
}

impl Drop for Installed {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn program_name() -> &'static str {
    if cfg!(windows) {
        "claude.exe"
    } else {
        "claude"
    }
}

#[test]
fn a_signed_in_plan_answers_the_check() {
    let installed = Installed::scenario("signed-in");
    let claude = installed.claude();
    let program = installed.program();
    assert_eq!(
        claude.version(&program).unwrap(),
        ClaudeCodeVersion::new(2, 1, 354)
    );
    let auth = claude.auth_status(&program).unwrap();
    assert_eq!(auth.sign_in, ClaudeSignIn::ClaudeAi);
    assert_eq!(auth.email.as_deref(), Some("user@example.com"));
    assert!(auth.ends_at.is_some());
    claude.tiny_run(&program).unwrap();

    // Who pays was asked first, then the request went in on standard
    // input, as one user message.
    let control = installed.log("control.txt").unwrap();
    assert!(control.contains("bardo-initialize"), "{control}");
    assert!(!control.contains(TINY_PROMPT));
    let stdin = installed.log("stdin.txt").unwrap();
    assert!(stdin.contains(TINY_PROMPT), "{stdin}");
    assert_eq!(stdin.lines().count(), 1);
    // Nothing the user or Bardo wrote is on the command line.
    let args = installed.log("args.txt").unwrap();
    assert!(!args.contains(TINY_PROMPT));
    for flag in [
        "--safe-mode",
        "--strict-mcp-config",
        "--no-session-persistence",
    ] {
        assert!(args.lines().any(|arg| arg == flag), "{flag} in {args}");
    }
    // Auto memory is off, and the run started in an empty folder.
    let env = installed.log("env.txt").unwrap();
    for set in [
        "CLAUDE_CODE_DISABLE_AUTO_MEMORY=1",
        "DISABLE_AUTOUPDATER=1",
        &format!(
            "CLAUDE_CODE_MAX_OUTPUT_TOKENS={}",
            PlanRunSettings::tiny().max_output_tokens
        ),
    ] {
        assert!(env.lines().any(|line| line == set), "{set} in {env}");
    }
    assert_eq!(installed.log("cwd.txt").unwrap(), "");
    // The run's folders are gone once it ended.
    let left = std::fs::read_dir(installed.runs())
        .map(|entries| entries.count())
        .unwrap_or(0);
    assert_eq!(left, 0);
}

#[test]
fn auth_status_says_what_claude_code_would_bill() {
    for (scenario, sign_in) in [
        ("not-signed-in", ClaudeSignIn::None),
        ("api-key", ClaudeSignIn::ApiKey),
    ] {
        let installed = Installed::scenario(scenario);
        let auth = installed
            .claude()
            .auth_status(&installed.program())
            .unwrap();
        assert_eq!(auth.sign_in, sign_in, "{scenario}");
        assert_eq!(auth.ends_at, None);
    }
}

#[test]
fn an_old_version_and_a_program_that_is_not_claude_code_are_told_apart() {
    let old = Installed::scenario("old-version");
    let version = old.claude().version(&old.program()).unwrap();
    assert!(!version.is_supported());

    let other = Installed::scenario("not-claude-code");
    let failure = other.claude().version(&other.program()).unwrap_err();
    assert_eq!(failure.kind, Kind::NotClaudeCode);
}

#[test]
fn a_file_that_is_gone_is_missing() {
    let installed = Installed::scenario("signed-in");
    let gone = installed.root.join("bin").join("gone.exe");
    let claude = installed.claude();
    assert_eq!(claude.version(&gone).unwrap_err().kind, Kind::Missing);
    assert_eq!(claude.tiny_run(&gone).unwrap_err().kind, Kind::Missing);
}

#[test]
fn a_run_another_credential_would_pay_ends_before_its_request() {
    let installed = Installed::scenario("key-in-use");
    let failure = installed
        .claude()
        .tiny_run(&installed.program())
        .unwrap_err();
    assert_eq!(failure.kind, Kind::NotThePlan, "{}", failure.detail);
    assert!(failure.detail.contains("/login managed key"));
    // It was asked who pays, and nothing more reached its standard input.
    assert!(installed.log("control.txt").is_some());
    let written = installed.log("stdin.txt").unwrap_or_default();
    assert_eq!(written, "");
}

#[test]
fn a_run_a_cloud_provider_would_pay_ends_before_its_request() {
    let installed = Installed::scenario("cloud");
    let failure = installed
        .claude()
        .tiny_run(&installed.program())
        .unwrap_err();
    assert_eq!(failure.kind, Kind::NotThePlan);
    assert!(failure.detail.contains("bedrock"), "{}", failure.detail);
    assert_eq!(installed.log("stdin.txt").unwrap_or_default(), "");
}

#[test]
fn no_credential_or_provider_of_bardos_environment_reaches_a_run() {
    let installed = Installed::scenario("signed-in");
    let inherited = [
        ("PATH", "/usr/bin"),
        ("ANTHROPIC_API_KEY", "sk-ant-x"),
        ("ANTHROPIC_BASE_URL", "https://proxy"),
        ("CLAUDE_CODE_USE_BEDROCK", "1"),
        ("CLAUDE_CONFIG_DIR", "/home/u/.claude"),
    ]
    .map(|(name, value)| (name.into(), value.into()))
    .to_vec();
    claude_code::run_once_from(
        inherited,
        &installed.program(),
        &installed.runs(),
        &PlanRunSettings::tiny(),
        "x",
        TINY_PROMPT,
        Duration::from_secs(20),
    )
    .unwrap();
    let env = installed.log("env.txt").unwrap();
    for gone in [
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_BASE_URL",
        "CLAUDE_CODE_USE_BEDROCK",
    ] {
        assert!(!env.contains(gone), "{gone} in {env}");
    }
    assert!(
        env.lines()
            .any(|line| line == "CLAUDE_CONFIG_DIR=/home/u/.claude")
    );
}

#[test]
fn a_refused_plan_limit_is_read_as_a_limit() {
    let installed = Installed::scenario("limit-refused");
    let failure = installed
        .claude()
        .tiny_run(&installed.program())
        .unwrap_err();
    assert_eq!(failure.kind, Kind::LimitReached);
}

#[test]
fn a_run_that_dies_without_a_result_fails() {
    let installed = Installed::scenario("dies");
    let failure = installed
        .claude()
        .tiny_run(&installed.program())
        .unwrap_err();
    assert_eq!(failure.kind, Kind::Failed);
}

#[test]
fn a_run_that_never_says_who_pays_is_given_up_with_nothing_written() {
    let installed = Installed::scenario("silent");
    let started = Instant::now();
    let failure = claude_code::run_once(
        &installed.program(),
        &installed.runs(),
        &PlanRunSettings::tiny(),
        "x",
        TINY_PROMPT,
        Duration::from_secs(2),
    )
    .unwrap_err();
    assert_eq!(failure.kind, Kind::Unreachable);
    assert!(started.elapsed() < Duration::from_secs(20));
    // It was only asked who pays; it never got to read a request.
    assert!(installed.log("reading").is_none());
    assert!(installed.log("stdin.txt").is_none());
}

/// npm installs Claude Code as `claude.cmd`, which cmd.exe runs: an
/// empty argument and a path with a space in it must reach it whole.
#[cfg(windows)]
#[test]
fn a_cmd_launcher_in_a_folder_with_a_space_gets_every_argument() {
    let installed = Installed::scenario("signed-in");
    let spaced = installed.root.join("with space");
    std::fs::create_dir_all(&spaced).unwrap();
    let bin = installed.program().parent().unwrap().to_path_buf();
    for entry in std::fs::read_dir(&bin).unwrap().flatten() {
        if entry.path().is_file() {
            std::fs::copy(entry.path(), spaced.join(entry.file_name())).unwrap();
        }
    }
    std::fs::rename(
        spaced.join(program_name()),
        spaced.join("claude-standin.exe"),
    )
    .unwrap();
    std::fs::write(
        spaced.join("claude.cmd"),
        "@\"%~dp0claude-standin.exe\" %*\r\n",
    )
    .unwrap();
    let runs = installed.root.join("runs with space");
    claude_code::run_once(
        &spaced.join("claude.cmd"),
        &runs,
        &PlanRunSettings::tiny(),
        "x",
        TINY_PROMPT,
        Duration::from_secs(30),
    )
    .unwrap();
    let args = std::fs::read_to_string(spaced.join("log").join("args.txt")).unwrap();
    let args: Vec<&str> = args.lines().collect();
    let after = |flag: &str| {
        args.iter()
            .position(|arg| *arg == flag)
            .and_then(|at| args.get(at + 1).copied())
    };
    assert_eq!(after("--tools"), Some(""), "{args:?}");
    let instructions = after("--system-prompt-file").unwrap();
    assert!(instructions.contains("runs with space"), "{instructions}");
    assert!(instructions.ends_with("instructions.md"), "{instructions}");
}

/// Ending a run ends the processes it started too (Windows Job Object).
#[cfg(windows)]
#[test]
fn ending_a_run_ends_its_whole_process_tree() {
    let installed = Installed::scenario("tree");
    let failure = claude_code::run_once(
        &installed.program(),
        &installed.runs(),
        &PlanRunSettings::tiny(),
        "x",
        TINY_PROMPT,
        Duration::from_secs(6),
    )
    .unwrap_err();
    assert_eq!(failure.kind, Kind::Failed);
    let pid = installed.log("child.pid").expect("the child started");
    let deadline = Instant::now() + Duration::from_secs(10);
    while running(pid.trim()) {
        assert!(Instant::now() < deadline, "child {pid} still runs");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(windows)]
fn running(pid: &str) -> bool {
    let out = std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\""))
}

// Writing text on the plan (#548): the stand-in replays a recorded run
// for each request.

use bardo_ai::claude_code::{LimitKept, RunLimiter, SessionRuns, write_text};
use bardo_domain::{
    ImageFormat, LimitReason, PlanLimitStatus, Provider, ProviderFailureKind as Fails, Stop,
    TextEffort, TextFormat, TextImage, TextModel, TextRequest, TokenUsage,
};

fn request(format: TextFormat) -> TextRequest {
    TextRequest {
        instructions: "You write short stories.".into(),
        prompt: "A lighthouse keeper, in two sentences.".into(),
        images: Vec::new(),
        format,
        model: TextModel::Main,
        effort: TextEffort::Careful,
        answer_tokens: None,
    }
}

fn write(
    installed: &Installed,
    request: &TextRequest,
    stop: &Stop,
    idle: Duration,
) -> Result<bardo_domain::GeneratedText, bardo_domain::ProviderFailure> {
    write_text(
        vec![("PATH".into(), "/usr/bin".into())],
        &installed.program(),
        &installed.runs(),
        SessionRuns {
            limiter: &RunLimiter::default(),
            limit: &LimitKept::default(),
        },
        request,
        stop,
        idle,
    )
}

const SCHEMA: &str = r#"{"type": "object", "properties": {"title": {"type": "string"}}, "required": ["title"], "additionalProperties": false}"#;

#[test]
fn prose_is_written_from_the_plan_with_the_api_routes_model_and_effort() {
    let installed = Installed::scenario("write-prose");
    let text = write(
        &installed,
        &request(TextFormat::Prose),
        &Stop::never(),
        Duration::from_secs(20),
    )
    .unwrap();
    assert_eq!(text.text, "The lighthouse keeper counted the ships.");
    assert_eq!(text.provider, Provider::ClaudePlan);
    assert_eq!(text.model, "claude-opus-5-6");
    // Every token sent, cache included, with the cache read apart.
    assert_eq!(
        text.usage,
        TokenUsage {
            input_tokens: 4_700,
            cached_input_tokens: 500,
            output_tokens: 240,
        }
    );
    let args = installed.log("args.txt").unwrap();
    let args: Vec<&str> = args.lines().collect();
    let after = |flag: &str| {
        args.iter()
            .position(|arg| *arg == flag)
            .and_then(|at| args.get(at + 1).copied())
    };
    assert_eq!(after("--model"), Some("claude-opus-5-6"));
    assert_eq!(after("--effort"), Some("high"));
    assert_eq!(after("--max-turns"), Some("3"));
    assert!(!args.contains(&"--json-schema"));
    assert!(!args.iter().any(|arg| arg.contains("lighthouse")));
    let env = installed.log("env.txt").unwrap();
    assert!(
        env.lines()
            .any(|line| line == "CLAUDE_CODE_MAX_OUTPUT_TOKENS=32000"),
        "{env}"
    );
    // The request went in as one user message, its instructions in a
    // file of the run's own.
    let stdin = installed.log("stdin.txt").unwrap();
    assert_eq!(stdin.lines().count(), 1);
    assert!(stdin.contains("A lighthouse keeper, in two sentences."));
}

#[test]
fn a_json_answer_is_read_from_its_structured_output() {
    let installed = Installed::scenario("write-json");
    let text = write(
        &installed,
        &request(TextFormat::Json {
            schema: SCHEMA.into(),
        }),
        &Stop::never(),
        Duration::from_secs(20),
    )
    .unwrap();
    let value: serde_json::Value = serde_json::from_str(&text.text).unwrap();
    assert_eq!(value["title"], "Night watch");
    assert_eq!(value["scenes"][0]["prompt"], "a lighthouse at dusk");
    // The schema went on one line, as Bardo wrote it, after its flag.
    let args = installed.log("args.txt").unwrap();
    let args: Vec<&str> = args.lines().collect();
    let at = args.iter().position(|arg| *arg == "--json-schema").unwrap();
    let schema: serde_json::Value = serde_json::from_str(args[at + 1]).unwrap();
    assert_eq!(schema["required"][0], "title");
}

#[test]
fn a_json_answer_without_its_structured_output_is_unreadable_and_says_what_it_used() {
    let installed = Installed::scenario("json-missing");
    let failure = write(
        &installed,
        &request(TextFormat::Json {
            schema: SCHEMA.into(),
        }),
        &Stop::never(),
        Duration::from_secs(20),
    )
    .unwrap_err();
    assert_eq!(failure.kind, Fails::Unexpected, "{}", failure.detail);
    assert_eq!(failure.provider, Some(Provider::ClaudePlan));
    assert!(failure.billed.is_some());
}

#[test]
fn an_answer_cut_at_the_token_limit_is_unreadable() {
    let installed = Installed::scenario("cut-short");
    let failure = write(
        &installed,
        &request(TextFormat::Prose),
        &Stop::never(),
        Duration::from_secs(20),
    )
    .unwrap_err();
    assert_eq!(failure.kind, Fails::Unexpected);
    assert!(failure.detail.contains("token limit"), "{}", failure.detail);
}

#[test]
fn an_answer_that_never_matched_its_schema_is_unreadable_and_kept_as_used() {
    let installed = Installed::scenario("schema-failed");
    let failure = write(
        &installed,
        &request(TextFormat::Json {
            schema: SCHEMA.into(),
        }),
        &Stop::never(),
        Duration::from_secs(20),
    )
    .unwrap_err();
    assert_eq!(failure.kind, Fails::Unexpected);
    assert!(
        failure.detail.contains("never matched the shape"),
        "{}",
        failure.detail
    );
    assert!(failure.billed.is_some());
}

#[test]
fn pictures_go_in_as_image_blocks_before_the_task() {
    let installed = Installed::scenario("write-prose");
    let mut asked = request(TextFormat::Prose);
    asked.images = vec![TextImage {
        bytes: vec![0x89, b'P', b'N', b'G'],
        format: ImageFormat::Png,
        label: Some("Thumbnail 1".into()),
    }];
    write(&installed, &asked, &Stop::never(), Duration::from_secs(20)).unwrap();
    let stdin = installed.log("stdin.txt").unwrap();
    let message: serde_json::Value = serde_json::from_str(stdin.trim()).unwrap();
    let blocks = message["message"]["content"].as_array().unwrap();
    assert_eq!(blocks[0]["text"], "Thumbnail 1");
    assert_eq!(blocks[1]["type"], "image");
    assert_eq!(blocks[1]["source"]["media_type"], "image/png");
    assert_eq!(blocks[1]["source"]["data"], "iVBORw==");
    assert_eq!(blocks[2]["text"], "A lighthouse keeper, in two sentences.");
}

#[test]
fn an_expired_sign_in_and_a_model_the_plan_lacks_are_told_apart() {
    let expired = Installed::scenario("sign-in-expired");
    let failure = write(
        &expired,
        &request(TextFormat::Prose),
        &Stop::never(),
        Duration::from_secs(20),
    )
    .unwrap_err();
    assert_eq!(failure.kind, Fails::Rejected, "{}", failure.detail);

    let lacking = Installed::scenario("model-missing");
    let failure = write(
        &lacking,
        &request(TextFormat::Prose),
        &Stop::never(),
        Duration::from_secs(20),
    )
    .unwrap_err();
    assert_eq!(failure.kind, Fails::NotAllowed);
    assert!(
        failure.detail.contains("claude-opus-5-6"),
        "{}",
        failure.detail
    );
}

#[test]
fn a_run_that_dies_after_its_request_is_a_lost_answer() {
    let installed = Installed::scenario("dies");
    let failure = write(
        &installed,
        &request(TextFormat::Prose),
        &Stop::never(),
        Duration::from_secs(20),
    )
    .unwrap_err();
    assert_eq!(failure.kind, Fails::AnswerLost, "{}", failure.detail);
    assert_eq!(failure.provider, Some(Provider::ClaudePlan));
}

#[test]
fn a_refused_limit_fails_the_text_as_a_limit() {
    let installed = Installed::scenario("limit-refused");
    let failure = write(
        &installed,
        &request(TextFormat::Prose),
        &Stop::never(),
        Duration::from_secs(20),
    )
    .unwrap_err();
    assert_eq!(failure.kind, Fails::LimitReached);
    // Nothing was written, so nothing is billed and the request may go
    // on the other route; the failure says when the plan resets.
    assert!(failure.refused_unbilled(), "{failure:?}");
    assert_eq!(
        failure.limit,
        Some(LimitReason::PlanLimit {
            resets_at: Some(UNIX_EPOCH + Duration::from_secs(1_797_785_400))
        })
    );
}

#[test]
fn a_plan_out_of_included_usage_asks_for_usage_credits_not_a_reset() {
    let installed = Installed::scenario("credits-required");
    let failure = write(
        &installed,
        &request(TextFormat::Prose),
        &Stop::never(),
        Duration::from_secs(20),
    )
    .unwrap_err();
    assert_eq!(failure.kind, Fails::LimitReached);
    assert_eq!(failure.limit, Some(LimitReason::UsageCreditsRequired));
    assert!(failure.refused_unbilled());
}

#[test]
fn a_limit_warning_lets_the_text_through_and_is_kept_for_the_session() {
    let installed = Installed::scenario("limit-warning");
    let claude = installed.claude();
    assert_eq!(claude.plan_limit(), None);
    let written = claude
        .write(
            &installed.program(),
            &request(TextFormat::Prose),
            &Stop::never(),
        )
        .unwrap();
    assert!(written.text.contains("lighthouse"));
    let limit = claude.plan_limit().unwrap();
    assert_eq!(limit.status, PlanLimitStatus::Warning);
    assert_eq!(limit.used_percent, Some(87));
    assert_eq!(limit.usage_credits_on, Some(true));
    assert_eq!(
        limit.resets_at,
        Some(UNIX_EPOCH + Duration::from_secs(1_797_785_400))
    );
}

#[test]
fn a_refusal_is_kept_as_the_plans_limit_from_a_check_too() {
    let installed = Installed::scenario("limit-refused");
    let claude = installed.claude();
    let failure = claude.tiny_run(&installed.program()).unwrap_err();
    assert_eq!(failure.kind, Kind::LimitReached);
    let limit = claude.plan_limit().unwrap();
    assert_eq!(limit.status, PlanLimitStatus::Refused);
    assert_eq!(failure.limit, Some(limit));
    assert_eq!(limit.used_percent, Some(100));
}

#[test]
fn stopped_before_its_request_is_written_nothing_is_counted() {
    let installed = Installed::scenario("silent");
    let started = Instant::now();
    let stop = Stop::when(move || started.elapsed() > Duration::from_millis(300));
    let failure = write(
        &installed,
        &request(TextFormat::Prose),
        &stop,
        Duration::from_secs(20),
    )
    .unwrap_err();
    assert_eq!(failure.kind, Fails::Unreachable, "{}", failure.detail);
    assert!(started.elapsed() < Duration::from_secs(10));
    assert!(installed.log("stdin.txt").is_none());
    assert!(failure.billed.is_none(), "{:?}", failure.billed);
}

#[test]
fn a_schema_is_measured_as_windows_quotes_it() {
    use bardo_ai::claude_code::quoted_length;
    assert_eq!(quoted_length("{}"), 4);
    assert_eq!(quoted_length(r#"{"a":"b\\"}"#), 11 + 2 + 6);
}

#[test]
fn stopped_after_its_request_is_written_the_answer_is_lost() {
    let installed = Installed::scenario("writing-slowly");
    let reading = installed.root.join("bin").join("log").join("stdin.txt");
    let stop = Stop::when(move || {
        std::fs::read_to_string(&reading).is_ok_and(|text| text.contains("lighthouse"))
    });
    let started = Instant::now();
    let failure = write(
        &installed,
        &request(TextFormat::Prose),
        &stop,
        Duration::from_secs(60),
    )
    .unwrap_err();
    assert_eq!(failure.kind, Fails::AnswerLost, "{}", failure.detail);
    assert!(started.elapsed() < Duration::from_secs(20));
}

#[test]
fn a_run_silent_past_the_idle_limit_is_ended_as_a_lost_answer() {
    let installed = Installed::scenario("writing-slowly");
    let started = Instant::now();
    let failure = write(
        &installed,
        &request(TextFormat::Prose),
        &Stop::never(),
        Duration::from_millis(800),
    )
    .unwrap_err();
    assert_eq!(failure.kind, Fails::AnswerLost, "{}", failure.detail);
    assert!(started.elapsed() < Duration::from_secs(20));
}

#[test]
fn a_json_request_is_never_put_through_a_cmd_launcher() {
    let installed = Installed::scenario("write-json");
    let launcher = installed.root.join("bin").join("claude.cmd");
    std::fs::write(&launcher, "@echo off\r\n").unwrap();
    let failure = write_text(
        Vec::new(),
        &launcher,
        &installed.runs(),
        SessionRuns {
            limiter: &RunLimiter::default(),
            limit: &LimitKept::default(),
        },
        &request(TextFormat::Json {
            schema: SCHEMA.into(),
        }),
        &Stop::never(),
        Duration::from_secs(20),
    )
    .unwrap_err();
    assert_eq!(failure.kind, Fails::LimitReached);
    assert_eq!(failure.limit, Some(LimitReason::PlanCannotTake));
    assert!(failure.refused_unbilled());
    assert!(failure.detail.contains("claude.exe"), "{}", failure.detail);
    assert!(installed.log("args.txt").is_none());
}

#[test]
fn at_most_two_runs_go_at_once_and_a_waiting_one_honours_stop() {
    let limiter = RunLimiter::default();
    let first = limiter.turn(&Stop::never()).unwrap();
    let second = limiter.turn(&Stop::never()).unwrap();
    assert_eq!(limiter.running(), 2);
    let started = Instant::now();
    let stop = Stop::when(move || started.elapsed() > Duration::from_millis(250));
    assert!(limiter.turn(&stop).is_none());
    assert!(started.elapsed() >= Duration::from_millis(250));
    drop(first);
    let third = limiter.turn(&Stop::never()).unwrap();
    assert_eq!(limiter.running(), 2);
    drop((second, third));
    assert_eq!(limiter.running(), 0);
}
