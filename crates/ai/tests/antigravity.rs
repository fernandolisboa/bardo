//! The user's Antigravity command line, played by a stand-in `agy` that
//! answers from the scenarios in `fixtures/google-plan/` (see its README).
//! Nothing here starts the real program or reaches Google.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bardo_ai::LocalAntigravity;
use bardo_ai::antigravity::{self, TINY_PROMPT};
use bardo_domain::{Antigravity, AntigravityFailureKind as Kind, AntigravityVersion};

/// A folder holding the stand-in under the program's name, one scenario's
/// files beside it, a home and the runs' folders; removed when dropped.
struct Installed {
    root: PathBuf,
}

impl Installed {
    fn scenario(name: &str) -> Self {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("bardo-agy-{}", uuid::Uuid::new_v4()));
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(root.join("home")).unwrap();
        let standin = env!("CARGO_BIN_EXE_claude-standin");
        let program = bin.join(program_name());
        if std::fs::hard_link(standin, &program).is_err() {
            std::fs::copy(standin, &program).unwrap();
        }
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/google-plan")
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

    fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    fn agy(&self) -> LocalAntigravity {
        LocalAntigravity::new(self.runs(), Some(self.home()))
    }

    fn log(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.root.join("bin").join("log").join(name)).ok()
    }

    fn tiny(
        &self,
        init_wait: Duration,
        limit: Duration,
    ) -> Result<bardo_domain::TinyRunReport, bardo_domain::AntigravityFailure> {
        antigravity::tiny_run_from(
            vec![
                ("PATH".into(), "/bin".into()),
                ("GEMINI_API_KEY".into(), "secret-key".into()),
                ("AGY_ADC_AUTH".into(), "1".into()),
            ],
            &self.program(),
            &self.runs(),
            "gemini-4-neon-low",
            init_wait,
            limit,
        )
    }
}

impl Drop for Installed {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn program_name() -> &'static str {
    if cfg!(windows) { "agy.exe" } else { "agy" }
}

const QUICK: Duration = Duration::from_secs(20);

#[test]
fn a_signed_in_plan_answers_the_check() {
    let installed = Installed::scenario("signed-in");
    let agy = installed.agy();
    let program = installed.program();
    assert_eq!(
        agy.version(&program).unwrap(),
        AntigravityVersion::new(1, 5, 30)
    );
    assert!(agy.signed_in(&program).unwrap());
    let models = agy.models(&program).unwrap();
    assert_eq!(models.lowest("gemini-4-neon"), Some("gemini-4-neon-low"));
    assert!(!models.offers("gemini-3.5-flash-lite"));
    let quota = agy.quota(&program).unwrap();
    assert_eq!(quota.buckets.len(), 2);
    assert_eq!(quota.buckets[0].name, "Gemini 4 Neon");
    assert_eq!(quota.buckets[0].remaining_percent, Some(62));

    let report = installed.tiny(QUICK, QUICK).unwrap();
    assert!(report.init_before_input);
    assert_eq!(
        report.conversation.as_deref(),
        Some("6f0c2b9e-0000-4000-8000-000000000577")
    );
    assert_eq!(report.tools.len(), 4);

    // The run's arguments, settings, input and environment.
    let args = installed.log("args.txt").unwrap();
    let args: Vec<&str> = args.lines().collect();
    assert_eq!(
        &args[..8],
        [
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--disable-slash-commands",
            "--sandbox",
            "--model",
            "gemini-4-neon-low",
        ]
    );
    assert_eq!(args[8], "--settings");
    assert!(!args.iter().any(|arg| arg.contains("dangerously")));
    let settings: serde_json::Value =
        serde_json::from_str(&installed.log("settings.json").unwrap()).unwrap();
    assert_eq!(settings["toolPermission"], "strict");
    let stdin = installed.log("stdin.txt").unwrap();
    let message: serde_json::Value = serde_json::from_str(stdin.trim()).unwrap();
    assert_eq!(message["message"]["content"], TINY_PROMPT);
    let env = installed.log("env.txt").unwrap();
    assert!(!env.contains("secret-key"));
    assert!(!env.contains("AGY_ADC_AUTH"));
    assert_eq!(installed.log("cwd.txt").unwrap(), "");
    // The run's folder goes with it, settings file included.
    assert_eq!(std::fs::read_dir(installed.runs()).unwrap().count(), 0);
}

#[test]
fn a_run_that_reports_init_only_after_the_message_is_still_checked() {
    let installed = Installed::scenario("init-after-input");
    let started = Instant::now();
    let report = installed.tiny(Duration::from_millis(300), QUICK).unwrap();
    assert!(!report.init_before_input);
    assert!(started.elapsed() < QUICK);
}

#[test]
fn not_signed_in_says_so_everywhere() {
    let installed = Installed::scenario("not-signed-in");
    let agy = installed.agy();
    let program = installed.program();
    assert!(!agy.signed_in(&program).unwrap());
    assert_eq!(agy.models(&program).unwrap_err().kind, Kind::NotSignedIn);
    assert_eq!(
        installed.tiny(QUICK, QUICK).unwrap_err().kind,
        Kind::NotSignedIn
    );
}

#[test]
fn a_run_whose_tools_are_not_denied_is_ended_before_its_message() {
    let installed = Installed::scenario("loose-tools");
    let failure = installed.tiny(QUICK, QUICK).unwrap_err();
    assert_eq!(failure.kind, Kind::ToolsNotDenied);
    // Nothing was written: the stand-in never read a message.
    assert_eq!(installed.log("stdin.txt").unwrap_or_default(), "");
}

#[test]
fn a_tool_that_ran_fails_the_run() {
    let installed = Installed::scenario("tool-ran");
    let failure = installed.tiny(QUICK, QUICK).unwrap_err();
    assert_eq!(failure.kind, Kind::ToolsNotDenied);
    assert!(failure.detail.contains("read_file"));
}

#[test]
fn a_loose_init_after_the_message_fails_the_run() {
    let installed = Installed::scenario("loose-after-input");
    let failure = installed
        .tiny(Duration::from_millis(300), QUICK)
        .unwrap_err();
    assert_eq!(failure.kind, Kind::ToolsNotDenied);
}

#[test]
fn a_tool_that_ran_and_failed_is_not_a_denied_one() {
    let installed = Installed::scenario("tool-failed");
    let failure = installed.tiny(QUICK, QUICK).unwrap_err();
    assert_eq!(failure.kind, Kind::ToolsNotDenied);
    assert!(failure.detail.contains("run_command"));
}

#[test]
fn a_quota_refusal_is_a_limit_and_the_quota_says_when_it_resets() {
    let installed = Installed::scenario("quota");
    assert_eq!(
        installed.tiny(QUICK, QUICK).unwrap_err().kind,
        Kind::LimitReached
    );
    let quota = installed.agy().quota(&installed.program()).unwrap();
    assert!(quota.any_used_up());
    assert!(quota.buckets[0].resets_at.is_some());
}

#[test]
fn an_unknown_model_is_told_apart() {
    let installed = Installed::scenario("unknown-model");
    assert_eq!(
        installed.tiny(QUICK, QUICK).unwrap_err().kind,
        Kind::ModelMissing
    );
}

#[test]
fn a_run_that_dies_or_goes_silent_fails() {
    let dies = Installed::scenario("dies");
    assert_eq!(dies.tiny(QUICK, QUICK).unwrap_err().kind, Kind::Unreachable);
    let silent = Installed::scenario("silent");
    let started = Instant::now();
    assert_eq!(
        silent.tiny(QUICK, Duration::from_secs(1)).unwrap_err().kind,
        Kind::Unreachable
    );
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn versions_and_programs_that_are_not_agy() {
    let old = Installed::scenario("old-version");
    let version = old.agy().version(&old.program()).unwrap();
    assert!(!version.is_supported());
    let other = Installed::scenario("not-agy");
    assert_eq!(
        other.agy().version(&other.program()).unwrap_err().kind,
        Kind::NotAntigravity
    );
    let gone = old.root.join("bin").join("nothing-here");
    assert_eq!(old.agy().version(&gone).unwrap_err().kind, Kind::Missing);
}

#[test]
fn the_settings_are_read_from_the_home_and_never_written() {
    let installed = Installed::scenario("signed-in");
    let agy = installed.agy();
    assert_eq!(agy.settings().unwrap(), Default::default());
    let file = antigravity::settings_file(&installed.home());
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let text = "{\"useG1Credits\":true,\"gcp\":{\"project\":\"p\"}}";
    std::fs::write(&file, text).unwrap();
    let settings = agy.settings().unwrap();
    assert!(settings.ai_credits_on);
    assert!(settings.cloud_project);
    installed.tiny(QUICK, QUICK).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
}
