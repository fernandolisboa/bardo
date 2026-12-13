//! The Claude plan's card (#547, ADR-0060): which Claude Code Bardo uses,
//! and whether it can write from the user's plan.
//!
//! Which installation is used is always the user's choice. Bardo lists
//! the ones it finds and uses the first of them, unless the user chose a
//! file: a chosen file wins, is kept in the profile, and is never replaced
//! by another one, even when it is gone (the card says so). Asking the
//! program starts it and waits, so a check is prepared here, run off the
//! UI thread and handed back, like a plan's credits check.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bardo_domain::{
    ClaudeAuth, ClaudeCode, ClaudeCodeFailureKind, ClaudeCodeVersion, ClaudeSignIn, UserProfile,
};

use crate::{AppError, Bardo, Text};

/// How the Claude Code in use was picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaudeCodePick {
    /// The first installation found.
    Found,
    /// The file the user chose.
    Chosen,
}

/// What the last check of the Claude Code in use found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaudePlanOutcome {
    /// Signed in to a plan, and a tiny run answered from it.
    Passed {
        version: ClaudeCodeVersion,
        auth: ClaudeAuth,
    },
    /// Older than the minimum: `claude update`.
    TooOld { version: ClaudeCodeVersion },
    /// Not signed in: `claude auth login`.
    NotSignedIn { version: ClaudeCodeVersion },
    /// Signed in with something that is not a plan, so its runs would be
    /// billed there.
    NotAPlan {
        version: ClaudeCodeVersion,
        sign_in: ClaudeSignIn,
    },
    /// Signed in to a plan, but asking it, or the tiny run, failed.
    Failed {
        version: Option<ClaudeCodeVersion>,
        auth: Option<ClaudeAuth>,
        kind: ClaudeCodeFailureKind,
    },
}

impl ClaudePlanOutcome {
    pub fn passed(&self) -> bool {
        matches!(self, ClaudePlanOutcome::Passed { .. })
    }

    pub fn version(&self) -> Option<ClaudeCodeVersion> {
        match self {
            ClaudePlanOutcome::Passed { version, .. }
            | ClaudePlanOutcome::TooOld { version }
            | ClaudePlanOutcome::NotSignedIn { version }
            | ClaudePlanOutcome::NotAPlan { version, .. } => Some(*version),
            ClaudePlanOutcome::Failed { version, .. } => *version,
        }
    }

    /// What the card says about it.
    pub fn message(&self) -> Text {
        match self {
            ClaudePlanOutcome::Passed { .. } => Text::ClaudePlanPassed,
            ClaudePlanOutcome::TooOld { .. } => Text::ClaudePlanTooOld,
            ClaudePlanOutcome::NotSignedIn { .. } => Text::ClaudePlanSignInSteps,
            ClaudePlanOutcome::NotAPlan { sign_in, .. } => Text::ClaudePlanNotAPlan(*sign_in),
            ClaudePlanOutcome::Failed { kind, .. } => Text::ClaudePlanFailure(*kind),
        }
    }
}

/// The card, as the settings screen shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudePlanStatus {
    /// Every installation found, in the order looked for.
    pub found: Vec<PathBuf>,
    /// The Claude Code in use and how it was picked; none when nothing
    /// was found and nothing chosen.
    pub in_use: Option<(PathBuf, ClaudeCodePick)>,
    /// The chosen file is not there any more. It stays in use: Bardo
    /// never swaps it for one it found.
    pub chosen_missing: bool,
    /// What the last check of the file in use found, if it was checked in
    /// this session.
    pub outcome: Option<ClaudePlanOutcome>,
    /// A check of it runs.
    pub checking: bool,
}

impl ClaudePlanStatus {
    /// Whether a check passed for the Claude Code in use: the plan route
    /// may be offered (#548).
    pub fn usable(&self) -> bool {
        self.outcome.as_ref().is_some_and(ClaudePlanOutcome::passed)
    }
}

/// What the app keeps for the card in this session.
#[derive(Debug, Default)]
pub(crate) struct ClaudePlanCard {
    found: Vec<PathBuf>,
    /// The last check, with the file it was about.
    checked: Option<(PathBuf, ClaudePlanOutcome)>,
    /// The file a running check is about.
    checking: Option<PathBuf>,
}

impl ClaudePlanCard {
    pub(crate) fn new(claude: &dyn ClaudeCode) -> Self {
        Self {
            found: claude.find(),
            ..Self::default()
        }
    }
}

/// A check prepared on the UI thread, run off it with [`ClaudePlanCheck::run`].
pub struct ClaudePlanCheck {
    program: PathBuf,
    claude: Arc<dyn ClaudeCode>,
}

impl std::fmt::Debug for ClaudePlanCheck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClaudePlanCheck")
            .field("program", &self.program)
            .finish_non_exhaustive()
    }
}

/// How a check ended, for [`Bardo::record_claude_plan_check`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudePlanChecked {
    pub program: PathBuf,
    pub outcome: ClaudePlanOutcome,
}

impl ClaudePlanCheck {
    /// The version first, then the sign-in, then one tiny run: each step
    /// only once the one before allows it, so an old version or a key
    /// sign-in never makes a run.
    pub fn run(self) -> ClaudePlanChecked {
        let outcome = check(self.claude.as_ref(), &self.program);
        ClaudePlanChecked {
            program: self.program,
            outcome,
        }
    }
}

fn check(claude: &dyn ClaudeCode, program: &Path) -> ClaudePlanOutcome {
    let failed = |version, auth, kind| ClaudePlanOutcome::Failed {
        version,
        auth,
        kind,
    };
    let version = match claude.version(program) {
        Ok(version) => version,
        Err(failure) => return failed(None, None, failure.kind),
    };
    if !version.is_supported() {
        return ClaudePlanOutcome::TooOld { version };
    }
    let auth = match claude.auth_status(program) {
        Ok(auth) => auth,
        Err(failure) => return failed(Some(version), None, failure.kind),
    };
    match auth.sign_in {
        ClaudeSignIn::None => return ClaudePlanOutcome::NotSignedIn { version },
        sign_in if !sign_in.is_plan() => {
            return ClaudePlanOutcome::NotAPlan { version, sign_in };
        }
        _ => {}
    }
    match claude.tiny_run(program) {
        Ok(()) => ClaudePlanOutcome::Passed { version, auth },
        Err(failure) => failed(Some(version), Some(auth), failure.kind),
    }
}

impl Bardo {
    /// The Claude plan's card.
    pub fn claude_plan(&self) -> ClaudePlanStatus {
        let card = &self.claude_plan;
        let chosen = self.profile.claude_code_path.clone();
        let in_use = match chosen {
            Some(path) => Some((path, ClaudeCodePick::Chosen)),
            None => card
                .found
                .first()
                .cloned()
                .map(|path| (path, ClaudeCodePick::Found)),
        };
        let chosen_missing = in_use
            .as_ref()
            .is_some_and(|(path, pick)| *pick == ClaudeCodePick::Chosen && !path.is_file());
        let program = in_use.as_ref().map(|(path, _)| path);
        ClaudePlanStatus {
            found: card.found.clone(),
            chosen_missing,
            outcome: card
                .checked
                .as_ref()
                .filter(|(path, _)| Some(path) == program)
                .map(|(_, outcome)| outcome.clone()),
            checking: card.checking.is_some() && card.checking.as_ref() == program,
            in_use,
        }
    }

    /// The day a sign-in ends, on this computer's calendar.
    pub fn claude_sign_in_ends(&self, at: std::time::SystemTime) -> String {
        self.catalog
            .date_here(&bardo_domain::local_time(at, &self.zone))
    }

    /// Looks for Claude Code again (the card opened, or after an install).
    pub fn find_claude_code(&mut self) {
        self.claude_plan.found = self.claude_code.find();
    }

    /// Uses `path` from now on, over whatever is found, and keeps it.
    pub fn choose_claude_code(&mut self, path: PathBuf) -> Result<(), AppError> {
        self.save_claude_code_path(Some(path))
    }

    /// Forgets the chosen file: the first installation found is used.
    pub fn use_found_claude_code(&mut self) -> Result<(), AppError> {
        self.find_claude_code();
        self.save_claude_code_path(None)
    }

    fn save_claude_code_path(&mut self, path: Option<PathBuf>) -> Result<(), AppError> {
        if path == self.profile.claude_code_path {
            return Ok(());
        }
        let updated = UserProfile {
            claude_code_path: path,
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        Ok(())
    }

    /// Prepares a check of the Claude Code in use; none when there is none
    /// or one already runs.
    pub fn claude_plan_check(&mut self) -> Option<ClaudePlanCheck> {
        if self.claude_plan.checking.is_some() {
            return None;
        }
        let (program, _) = self.claude_plan().in_use?;
        self.claude_plan.checking = Some(program.clone());
        Some(ClaudePlanCheck {
            program,
            claude: Arc::clone(&self.claude_code),
        })
    }

    /// Keeps what a check found, for the file it checked.
    pub fn record_claude_plan_check(&mut self, checked: ClaudePlanChecked) {
        self.claude_plan.checking = None;
        self.claude_plan.checked = Some((checked.program, checked.outcome));
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use bardo_domain::{ClaudeCodeFailure, ClaudeSignIn};

    use super::*;

    /// What one fake installation answers, from the recorded scenarios of
    /// `crates/ai/tests/fixtures/claude-plan`.
    #[derive(Debug, Clone)]
    pub(crate) struct Answers {
        pub version: Result<ClaudeCodeVersion, ClaudeCodeFailureKind>,
        pub auth: Result<ClaudeAuth, ClaudeCodeFailureKind>,
        pub run: Result<(), ClaudeCodeFailureKind>,
    }

    impl Answers {
        pub(crate) fn signed_in() -> Self {
            Self {
                version: Ok(ClaudeCodeVersion::new(2, 1, 318)),
                auth: Ok(ClaudeAuth {
                    sign_in: ClaudeSignIn::ClaudeAi,
                    email: Some("user@example.com".into()),
                    ends_at: None,
                }),
                run: Ok(()),
            }
        }

        pub(crate) fn with_sign_in(sign_in: ClaudeSignIn) -> Self {
            let mut answers = Self::signed_in();
            answers.auth = Ok(ClaudeAuth {
                sign_in,
                email: None,
                ends_at: None,
            });
            answers
        }
    }

    /// Claude Code installations that answer as told, and what was asked.
    #[derive(Default)]
    pub(crate) struct FakeClaudeCode {
        pub found: Mutex<Vec<PathBuf>>,
        pub answers: Mutex<HashMap<PathBuf, Answers>>,
        pub asked: Mutex<Vec<(&'static str, PathBuf)>>,
    }

    impl FakeClaudeCode {
        pub(crate) fn answer(&self, program: &Path, answers: Answers) {
            self.answers
                .lock()
                .unwrap()
                .insert(program.to_path_buf(), answers);
        }

        fn answers(&self, call: &'static str, program: &Path) -> Option<Answers> {
            self.asked
                .lock()
                .unwrap()
                .push((call, program.to_path_buf()));
            self.answers.lock().unwrap().get(program).cloned()
        }

        pub(crate) fn calls(&self) -> Vec<&'static str> {
            self.asked
                .lock()
                .unwrap()
                .iter()
                .map(|(call, _)| *call)
                .collect()
        }
    }

    fn missing() -> ClaudeCodeFailure {
        ClaudeCodeFailure::new(ClaudeCodeFailureKind::Missing, "")
    }

    impl ClaudeCode for FakeClaudeCode {
        fn find(&self) -> Vec<PathBuf> {
            self.found.lock().unwrap().clone()
        }

        fn version(&self, program: &Path) -> Result<ClaudeCodeVersion, ClaudeCodeFailure> {
            let answers = self.answers("version", program).ok_or_else(missing)?;
            answers
                .version
                .map_err(|kind| ClaudeCodeFailure::new(kind, ""))
        }

        fn auth_status(&self, program: &Path) -> Result<ClaudeAuth, ClaudeCodeFailure> {
            let answers = self.answers("auth", program).ok_or_else(missing)?;
            answers
                .auth
                .map_err(|kind| ClaudeCodeFailure::new(kind, ""))
        }

        fn tiny_run(&self, program: &Path) -> Result<(), ClaudeCodeFailure> {
            let answers = self.answers("run", program).ok_or_else(missing)?;
            answers.run.map_err(|kind| ClaudeCodeFailure::new(kind, ""))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bardo_domain::ClaudeSignIn;
    use bardo_storage::MemorySecretStore;

    use super::testing::{Answers, FakeClaudeCode};
    use super::*;
    use crate::{Providers, Repositories, testing};

    struct Harness {
        db: Arc<bardo_storage::Database>,
        claude: Arc<FakeClaudeCode>,
        folder: PathBuf,
    }

    impl Harness {
        fn new() -> Self {
            let folder =
                std::env::temp_dir().join(format!("bardo-claude-plan-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&folder).unwrap();
            Self {
                db: Arc::new(bardo_storage::Database::open_in_memory().unwrap()),
                claude: Arc::default(),
                folder,
            }
        }

        /// A file that exists, answering as told.
        fn installed(&self, name: &str, answers: Answers) -> PathBuf {
            let path = self.folder.join(name);
            std::fs::write(&path, b"").unwrap();
            self.claude.answer(&path, answers);
            path
        }

        fn found(&self, paths: &[&PathBuf]) {
            *self.claude.found.lock().unwrap() = paths.iter().map(|path| (*path).clone()).collect();
        }

        /// Starts (or restarts) Bardo over the same database.
        fn start(&self) -> Bardo {
            let repositories =
                Repositories::shared(Arc::clone(&self.db), Arc::new(MemorySecretStore::default()));
            let providers = Providers {
                claude_code: Arc::clone(&self.claude) as _,
                ..testing::providers()
            };
            Bardo::start(repositories, providers, Some("en-US")).unwrap()
        }
    }

    impl Drop for Harness {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }

    fn checked(app: &mut Bardo) -> ClaudePlanStatus {
        let check = app.claude_plan_check().expect("something to check");
        let done = check.run();
        app.record_claude_plan_check(done);
        app.claude_plan()
    }

    #[test]
    fn nothing_found_and_nothing_chosen_has_nothing_to_check() {
        let h = Harness::new();
        let mut app = h.start();
        let status = app.claude_plan();
        assert_eq!(status.in_use, None);
        assert!(status.found.is_empty());
        assert!(!status.usable());
        assert!(app.claude_plan_check().is_none());
    }

    #[test]
    fn the_first_installation_found_is_used_and_a_check_passes_on_a_plan() {
        let h = Harness::new();
        let first = h.installed("first.exe", Answers::signed_in());
        let second = h.installed("second.cmd", Answers::signed_in());
        h.found(&[&first, &second]);
        let mut app = h.start();
        let status = app.claude_plan();
        assert_eq!(status.found, vec![first.clone(), second]);
        assert_eq!(status.in_use, Some((first, ClaudeCodePick::Found)));
        assert_eq!(status.outcome, None);
        let status = checked(&mut app);
        assert!(status.usable(), "{status:?}");
        assert_eq!(h.claude.calls(), ["version", "auth", "run"]);
        assert_eq!(status.outcome.unwrap().message(), Text::ClaudePlanPassed);
    }

    #[test]
    fn a_chosen_file_wins_survives_a_restart_and_can_be_cleared() {
        let h = Harness::new();
        let found = h.installed("found.exe", Answers::signed_in());
        let chosen = h.installed("chosen.exe", Answers::signed_in());
        h.found(&[&found]);
        let mut app = h.start();
        app.choose_claude_code(chosen.clone()).unwrap();
        assert_eq!(
            app.claude_plan().in_use,
            Some((chosen.clone(), ClaudeCodePick::Chosen))
        );

        let mut app = h.start();
        assert_eq!(
            app.claude_plan().in_use,
            Some((chosen.clone(), ClaudeCodePick::Chosen))
        );
        checked(&mut app);
        assert_eq!(h.claude.asked.lock().unwrap()[0].1, chosen);

        app.use_found_claude_code().unwrap();
        let status = app.claude_plan();
        assert_eq!(status.in_use, Some((found, ClaudeCodePick::Found)));
        // The check was of the other file: it says nothing of this one.
        assert_eq!(status.outcome, None);
        assert_eq!(
            h.start().claude_plan().in_use.unwrap().1,
            ClaudeCodePick::Found
        );
    }

    #[test]
    fn a_chosen_file_that_is_gone_stays_chosen_and_says_so() {
        let h = Harness::new();
        let found = h.installed("found.exe", Answers::signed_in());
        h.found(&[&found]);
        let mut app = h.start();
        let gone = h.folder.join("gone.exe");
        app.choose_claude_code(gone.clone()).unwrap();
        let status = app.claude_plan();
        assert!(status.chosen_missing);
        assert_eq!(status.in_use, Some((gone, ClaudeCodePick::Chosen)));
        let status = checked(&mut app);
        assert_eq!(
            status.outcome,
            Some(ClaudePlanOutcome::Failed {
                version: None,
                auth: None,
                kind: ClaudeCodeFailureKind::Missing,
            })
        );
        assert!(!status.usable());
    }

    #[test]
    fn a_chosen_file_that_is_not_claude_code_says_so() {
        let h = Harness::new();
        let other = h.installed(
            "notepad.exe",
            Answers {
                version: Err(ClaudeCodeFailureKind::NotClaudeCode),
                ..Answers::signed_in()
            },
        );
        let mut app = h.start();
        app.choose_claude_code(other).unwrap();
        let status = checked(&mut app);
        assert_eq!(
            status.outcome.unwrap().message(),
            Text::ClaudePlanFailure(ClaudeCodeFailureKind::NotClaudeCode)
        );
        assert_eq!(h.claude.calls(), ["version"]);
    }

    #[test]
    fn an_old_version_stops_before_the_sign_in_is_read() {
        let h = Harness::new();
        let old = h.installed(
            "old.exe",
            Answers {
                version: Ok(ClaudeCodeVersion::new(2, 1, 300)),
                ..Answers::signed_in()
            },
        );
        h.found(&[&old]);
        let mut app = h.start();
        let status = checked(&mut app);
        assert_eq!(
            status.outcome,
            Some(ClaudePlanOutcome::TooOld {
                version: ClaudeCodeVersion::new(2, 1, 300)
            })
        );
        assert_eq!(h.claude.calls(), ["version"]);
    }

    #[test]
    fn each_sign_in_shows_its_state_and_only_a_plan_makes_a_run() {
        let cases = [
            (ClaudeSignIn::None, Text::ClaudePlanSignInSteps),
            (
                ClaudeSignIn::ApiKey,
                Text::ClaudePlanNotAPlan(ClaudeSignIn::ApiKey),
            ),
            (
                ClaudeSignIn::ApiKeyHelper,
                Text::ClaudePlanNotAPlan(ClaudeSignIn::ApiKeyHelper),
            ),
            (
                ClaudeSignIn::ThirdParty,
                Text::ClaudePlanNotAPlan(ClaudeSignIn::ThirdParty),
            ),
            (
                ClaudeSignIn::Unknown,
                Text::ClaudePlanNotAPlan(ClaudeSignIn::Unknown),
            ),
        ];
        for (sign_in, text) in cases {
            let h = Harness::new();
            let program = h.installed("claude.exe", Answers::with_sign_in(sign_in));
            h.found(&[&program]);
            let mut app = h.start();
            let status = checked(&mut app);
            assert_eq!(status.outcome.unwrap().message(), text, "{sign_in:?}");
            assert_eq!(h.claude.calls(), ["version", "auth"], "{sign_in:?}");
        }
        for sign_in in [ClaudeSignIn::ClaudeAi, ClaudeSignIn::OauthToken] {
            let h = Harness::new();
            let program = h.installed("claude.exe", Answers::with_sign_in(sign_in));
            h.found(&[&program]);
            let mut app = h.start();
            assert!(checked(&mut app).usable(), "{sign_in:?}");
        }
    }

    #[test]
    fn a_failed_tiny_run_says_why_and_keeps_what_was_read() {
        for kind in [
            ClaudeCodeFailureKind::NotThePlan,
            ClaudeCodeFailureKind::LimitReached,
            ClaudeCodeFailureKind::SignInRefused,
            ClaudeCodeFailureKind::Unreachable,
        ] {
            let h = Harness::new();
            let program = h.installed(
                "claude.exe",
                Answers {
                    run: Err(kind),
                    ..Answers::signed_in()
                },
            );
            h.found(&[&program]);
            let mut app = h.start();
            let outcome = checked(&mut app).outcome.unwrap();
            assert_eq!(outcome.message(), Text::ClaudePlanFailure(kind));
            assert_eq!(outcome.version(), Some(ClaudeCodeVersion::new(2, 1, 318)));
        }
    }

    #[test]
    fn one_check_at_a_time_and_a_late_answer_only_speaks_for_its_file() {
        let h = Harness::new();
        let found = h.installed("found.exe", Answers::signed_in());
        let chosen = h.installed("chosen.exe", Answers::signed_in());
        h.found(&[&found]);
        let mut app = h.start();
        let check = app.claude_plan_check().unwrap();
        assert!(app.claude_plan().checking);
        assert!(app.claude_plan_check().is_none());
        app.choose_claude_code(chosen).unwrap();
        // The running check was of the file found, not the one in use.
        assert!(!app.claude_plan().checking);
        app.record_claude_plan_check(check.run());
        assert_eq!(app.claude_plan().outcome, None);
        app.use_found_claude_code().unwrap();
        assert!(app.claude_plan().usable());
    }

    #[test]
    fn looking_again_finds_a_new_install() {
        let h = Harness::new();
        let mut app = h.start();
        assert!(app.claude_plan().in_use.is_none());
        let installed = h.installed("claude.exe", Answers::signed_in());
        h.found(&[&installed]);
        app.find_claude_code();
        assert_eq!(
            app.claude_plan().in_use,
            Some((installed, ClaudeCodePick::Found))
        );
    }
}
