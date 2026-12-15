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

// Writing text on the plan (#578): the stand-in replays a recorded run
// for each request.

use bardo_ai::antigravity::{REQUEST_HEAD, TextRun, write_text};
use bardo_ai::claude_code::RunLimiter;
use bardo_domain::{
    ImageFormat, LimitReason, Provider, ProviderFailureKind as Fails, Stop, TextEffort, TextFormat,
    TextImage, TextModel, TextRequest, TokenUsage,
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

const SCHEMA: &str =
    r#"{"type": "object", "properties": {"title": {"type": "string"}}, "required": ["title"]}"#;

impl Installed {
    fn write_with(
        &self,
        request: &TextRequest,
        stop: &Stop,
        idle: Duration,
        init_wait: Duration,
    ) -> Result<bardo_domain::GeneratedText, bardo_domain::ProviderFailure> {
        write_text(
            TextRun {
                inherited: vec![
                    ("PATH".into(), "/bin".into()),
                    ("GEMINI_API_KEY".into(), "secret-key".into()),
                ],
                program: &self.program(),
                runs_under: &self.runs(),
                limiter: &RunLimiter::default(),
                slug: "gemini-4-neon-high",
                model: "gemini-4-neon",
                idle,
                init_wait,
            },
            request,
            stop,
        )
    }

    fn write(
        &self,
        request: &TextRequest,
    ) -> Result<bardo_domain::GeneratedText, bardo_domain::ProviderFailure> {
        self.write_with(request, &Stop::never(), QUICK, QUICK)
    }

    fn args(&self) -> Vec<String> {
        self.log("args.txt")
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

#[test]
fn prose_is_written_on_the_plan_after_the_tools_are_seen_denied() {
    let installed = Installed::scenario("write-prose");
    let text = installed.write(&request(TextFormat::Prose)).unwrap();
    // The last turn's whole answer, not every turn's words run together.
    assert_eq!(text.text, "The lighthouse keeper counted the ships.");
    assert_eq!(text.provider, Provider::GooglePlan);
    assert_eq!(text.model, "gemini-4-neon");
    // Every token sent (the program's own prompt with it), the cache read
    // apart, and thinking billed as output.
    assert_eq!(
        text.usage,
        TokenUsage {
            input_tokens: 5_200,
            cached_input_tokens: 500,
            output_tokens: 300,
        }
    );
    let args = installed.args();
    let after = |flag: &str| {
        args.iter()
            .position(|arg| arg == flag)
            .and_then(|at| args.get(at + 1).cloned())
    };
    assert_eq!(after("--model").as_deref(), Some("gemini-4-neon-high"));
    assert!(!args.iter().any(|arg| arg == "--json-schema"));
    assert!(!args.iter().any(|arg| arg.contains("lighthouse")));
    // One user message: the head, the instructions, then the task.
    let stdin = installed.log("stdin.txt").unwrap();
    assert_eq!(stdin.lines().count(), 1);
    let message: serde_json::Value = serde_json::from_str(stdin.trim()).unwrap();
    let content = message["message"]["content"].as_str().unwrap();
    assert!(content.starts_with(REQUEST_HEAD), "{content}");
    let instructions = content.find("You write short stories.").unwrap();
    let task = content.find("A lighthouse keeper").unwrap();
    assert!(instructions < task);
    let settings: serde_json::Value =
        serde_json::from_str(&installed.log("settings.json").unwrap()).unwrap();
    assert_eq!(settings["toolPermission"], "strict");
    assert_eq!(settings["useG1Credits"], false);
    assert!(!installed.log("env.txt").unwrap().contains("secret-key"));
    assert_eq!(std::fs::read_dir(installed.runs()).unwrap().count(), 0);
}

#[test]
fn a_json_answer_is_read_from_its_structured_output_with_the_schema_in_a_file() {
    let installed = Installed::scenario("write-json");
    let text = installed
        .write(&request(TextFormat::Json {
            schema: SCHEMA.into(),
        }))
        .unwrap();
    let value: serde_json::Value = serde_json::from_str(&text.text).unwrap();
    assert_eq!(value["scenes"][0]["prompt"], "a lighthouse at dusk");
    let args = installed.args();
    let at = args.iter().position(|arg| arg == "--json-schema").unwrap();
    assert!(args[at + 1].ends_with("schema.json"), "{args:?}");
    assert_eq!(installed.log("schema.json").unwrap(), SCHEMA);
    // The schema's file goes with the run.
    assert!(!Path::new(&args[at + 1]).exists());
}

#[test]
fn an_answer_bardo_cannot_read_fails_saying_what_it_used() {
    for (name, format) in [
        (
            "write-json-missing",
            TextFormat::Json {
                schema: SCHEMA.into(),
            },
        ),
        ("write-cut", TextFormat::Prose),
    ] {
        let installed = Installed::scenario(name);
        let failure = installed.write(&request(format)).unwrap_err();
        assert_eq!(failure.kind, Fails::Unexpected, "{name}");
        assert_eq!(failure.provider, Some(Provider::GooglePlan), "{name}");
        assert!(failure.billed.is_some(), "{name}");
    }
}

#[test]
fn a_request_with_pictures_never_runs_and_may_go_to_the_key() {
    let installed = Installed::scenario("write-prose");
    let mut asked = request(TextFormat::Prose);
    asked.images.push(TextImage {
        format: ImageFormat::Png,
        bytes: vec![1, 2, 3],
        label: None,
    });
    let failure = installed.write(&asked).unwrap_err();
    assert_eq!(failure.limit, Some(LimitReason::PlanCannotTake));
    assert!(failure.refused_unbilled());
    assert!(installed.log("args.txt").is_none());
}

#[test]
fn a_quota_refusal_before_the_answer_is_a_plan_limit() {
    let installed = Installed::scenario("quota");
    let failure = installed.write(&request(TextFormat::Prose)).unwrap_err();
    assert_eq!(failure.kind, Fails::LimitReached);
    assert_eq!(
        failure.limit,
        Some(LimitReason::PlanLimit { resets_at: None })
    );
    assert!(failure.refused_unbilled());
    assert_eq!(failure.provider, Some(Provider::GooglePlan));
}

#[test]
fn a_rate_limit_before_the_answer_is_never_a_plan_limit() {
    let installed = Installed::scenario("write-rate-limit");
    let failure = installed.write(&request(TextFormat::Prose)).unwrap_err();
    assert_eq!(failure.kind, Fails::LimitReached);
    assert_eq!(failure.limit, Some(LimitReason::RateLimit));
}

#[test]
fn a_quota_refusal_after_the_answer_began_is_a_lost_answer() {
    let installed = Installed::scenario("write-quota-midway");
    let failure = installed.write(&request(TextFormat::Prose)).unwrap_err();
    assert_eq!(failure.kind, Fails::AnswerLost);
    assert_eq!(failure.limit, None);
}

#[test]
fn not_signed_in_and_an_unknown_model_send_nothing_and_say_why() {
    let installed = Installed::scenario("not-signed-in");
    let failure = installed.write(&request(TextFormat::Prose)).unwrap_err();
    assert_eq!(failure.kind, Fails::NotAllowed);
    assert!(failure.detail.contains("sign in"), "{}", failure.detail);
    assert!(failure.billed.is_none());
    let installed = Installed::scenario("unknown-model");
    let failure = installed.write(&request(TextFormat::Prose)).unwrap_err();
    assert_eq!(failure.kind, Fails::NotAllowed);
    assert!(
        failure.detail.contains("gemini-4-neon-high"),
        "{}",
        failure.detail
    );
}

#[test]
fn a_run_that_dies_after_its_request_is_a_lost_answer() {
    let installed = Installed::scenario("dies");
    let failure = installed.write(&request(TextFormat::Prose)).unwrap_err();
    assert_eq!(failure.kind, Fails::AnswerLost);
}

#[test]
fn a_run_that_shows_no_init_before_the_request_is_never_given_it() {
    let installed = Installed::scenario("init-after-input");
    let started = Instant::now();
    let failure = installed
        .write_with(
            &request(TextFormat::Prose),
            &Stop::never(),
            QUICK,
            Duration::from_millis(300),
        )
        .unwrap_err();
    assert_eq!(failure.kind, Fails::NotAllowed);
    assert!(started.elapsed() < QUICK);
    assert_eq!(installed.log("stdin.txt").unwrap_or_default(), "");
}

#[test]
fn loose_tools_end_the_run_before_its_request() {
    let installed = Installed::scenario("loose-tools");
    let failure = installed.write(&request(TextFormat::Prose)).unwrap_err();
    assert_eq!(failure.kind, Fails::NotAllowed);
    assert_eq!(installed.log("stdin.txt").unwrap_or_default(), "");
}

#[test]
fn a_tool_that_ran_ends_the_run() {
    for name in ["tool-ran", "tool-failed"] {
        let installed = Installed::scenario(name);
        let failure = installed.write(&request(TextFormat::Prose)).unwrap_err();
        assert_eq!(failure.kind, Fails::NotAllowed, "{name}");
        assert!(failure.detail.contains("a tool ran"), "{name}");
    }
}

#[test]
fn a_stopped_or_silent_run_is_ended_as_a_lost_answer() {
    let installed = Installed::scenario("silent");
    let started = Instant::now();
    let stop = Stop::when(move || started.elapsed() > Duration::from_millis(500));
    let failure = installed
        .write_with(&request(TextFormat::Prose), &stop, QUICK, QUICK)
        .unwrap_err();
    assert_eq!(failure.kind, Fails::AnswerLost);
    assert!(started.elapsed() < Duration::from_secs(4));

    let installed = Installed::scenario("silent");
    let started = Instant::now();
    let failure = installed
        .write_with(
            &request(TextFormat::Prose),
            &Stop::never(),
            Duration::from_millis(500),
            QUICK,
        )
        .unwrap_err();
    assert_eq!(failure.kind, Fails::AnswerLost);
    assert!(
        failure.detail.contains("said nothing"),
        "{}",
        failure.detail
    );
    assert!(started.elapsed() < Duration::from_secs(4));
}

#[test]
fn stopped_before_the_request_nothing_was_sent() {
    let installed = Installed::scenario("init-after-input");
    let failure = installed
        .write_with(
            &request(TextFormat::Prose),
            &Stop::when(|| true),
            QUICK,
            QUICK,
        )
        .unwrap_err();
    assert_eq!(failure.kind, Fails::Unreachable);
    assert!(installed.log("args.txt").is_none());
}

/// A cancelled job ends the run and every process it started (Windows Job
/// Object).
#[cfg(windows)]
#[test]
fn a_stopped_run_ends_its_whole_process_tree() {
    let installed = Installed::scenario("write-tree");
    let started = Instant::now();
    let stop = Stop::when(move || started.elapsed() > Duration::from_secs(2));
    let failure = installed
        .write_with(&request(TextFormat::Prose), &stop, QUICK, QUICK)
        .unwrap_err();
    assert_eq!(failure.kind, Fails::AnswerLost);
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

#[test]
fn at_most_two_plan_runs_go_at_once() {
    let limiter = RunLimiter::default();
    let installed = Installed::scenario("write-prose");
    let first = limiter.turn(&Stop::never()).unwrap();
    let second = limiter.turn(&Stop::never()).unwrap();
    let started = Instant::now();
    let stop = Stop::when(move || started.elapsed() > Duration::from_millis(300));
    let failure = write_text(
        TextRun {
            inherited: Vec::new(),
            program: &installed.program(),
            runs_under: &installed.runs(),
            limiter: &limiter,
            slug: "gemini-4-neon-high",
            model: "gemini-4-neon",
            idle: QUICK,
            init_wait: QUICK,
        },
        &request(TextFormat::Prose),
        &stop,
    )
    .unwrap_err();
    // It waited for a turn and gave up with nothing run.
    assert_eq!(failure.kind, Fails::Unreachable);
    assert!(installed.log("args.txt").is_none());
    drop((first, second));
    assert_eq!(limiter.running(), 0);
}
