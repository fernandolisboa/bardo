//! The user's Claude Code, played by a stand-in `claude` that answers from
//! the scenarios in `fixtures/claude-plan/` (see its README). Nothing here
//! starts the real Claude Code or reaches Anthropic.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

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
        ClaudeCodeVersion::new(2, 1, 318)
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
