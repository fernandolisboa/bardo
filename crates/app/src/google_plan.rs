//! The Google AI plan's card (#577, ADR-0061): which Antigravity command
//! line Bardo uses, what it says about the plan, the terms the user ticks,
//! and whether a tiny run answered from the plan.
//!
//! Which installation is used is always the user's choice, as on the
//! Claude plan's card: a chosen file wins, is kept in the profile and is
//! never replaced by one found. Asking the program starts it and waits, so
//! a check is prepared here, run off the UI thread and handed back. The
//! tiny run sends an Antigravity Interaction to Google, so it waits for
//! the tick; everything before it asks the program only.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use bardo_domain::{
    Antigravity, AntigravityFailureKind, AntigravityModels, AntigravityPayer, AntigravityQuota,
    AntigravityVersion, TinyRunReport, UserProfile,
};

use crate::{AppError, Bardo, ClaudeCodePick, Text};

/// Bardo's Gemini text models, as the key route names them: the main
/// models first, then the quick one.
pub const GOOGLE_MODELS: [&str; 4] = [
    bardo_ai::gemini_text::MAIN_MODELS[0],
    bardo_ai::gemini_text::MAIN_MODELS[1],
    bardo_ai::gemini_text::MAIN_MODELS[2],
    bardo_ai::gemini_text::QUICK_MODEL,
];

/// What the last check of the program in use found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GooglePlanOutcome {
    /// Signed in, the plan pays, a main model is listed, the terms are
    /// ticked and a tiny run answered from the plan with every tool
    /// denied.
    Passed {
        version: AntigravityVersion,
        /// Bardo's models the plan lists, in [`GOOGLE_MODELS`] order.
        models: Vec<&'static str>,
        /// Every slug `agy models` listed: a plan run picks its own from
        /// them (#578).
        listed: AntigravityModels,
        report: TinyRunReport,
    },
    /// The tiny run answered, but its `init` event came only once a
    /// message was written (#578): Bardo never writes a request before
    /// the run shows every tool denied, so the plan cannot write yet.
    InitLate { version: AntigravityVersion },
    /// Older than the minimum: `agy update`.
    TooOld { version: AntigravityVersion },
    /// Not signed in: the steps to sign in, in a terminal.
    NotSignedIn { version: AntigravityVersion },
    /// Its settings send the requests to a key or a cloud project.
    NotThePlan {
        version: AntigravityVersion,
        payer: AntigravityPayer,
    },
    /// The plan lists none of Bardo's main models.
    NoModel { version: AntigravityVersion },
    /// Everything before the tiny run passed; the run waits for the tick.
    WaitsForTerms {
        version: AntigravityVersion,
        models: Vec<&'static str>,
    },
    /// Asking it, or the tiny run, failed.
    Failed {
        version: Option<AntigravityVersion>,
        kind: AntigravityFailureKind,
    },
}

impl GooglePlanOutcome {
    pub fn passed(&self) -> bool {
        matches!(self, GooglePlanOutcome::Passed { .. })
    }

    pub fn version(&self) -> Option<AntigravityVersion> {
        match self {
            GooglePlanOutcome::Passed { version, .. }
            | GooglePlanOutcome::TooOld { version }
            | GooglePlanOutcome::NotSignedIn { version }
            | GooglePlanOutcome::NotThePlan { version, .. }
            | GooglePlanOutcome::NoModel { version }
            | GooglePlanOutcome::InitLate { version }
            | GooglePlanOutcome::WaitsForTerms { version, .. } => Some(*version),
            GooglePlanOutcome::Failed { version, .. } => *version,
        }
    }

    /// Bardo's models the plan lists, when the check got that far.
    pub fn models(&self) -> &[&'static str] {
        match self {
            GooglePlanOutcome::Passed { models, .. }
            | GooglePlanOutcome::WaitsForTerms { models, .. } => models,
            _ => &[],
        }
    }

    /// What the card says about it.
    pub fn message(&self) -> Text {
        match self {
            GooglePlanOutcome::Passed { .. } => Text::GooglePlanPassed,
            GooglePlanOutcome::TooOld { .. } => Text::GooglePlanTooOld,
            GooglePlanOutcome::NotSignedIn { .. } => Text::GooglePlanSignInSteps,
            GooglePlanOutcome::NotThePlan { payer, .. } => Text::GooglePlanNotThePlan(*payer),
            GooglePlanOutcome::NoModel { .. } => Text::GooglePlanNoModel,
            GooglePlanOutcome::InitLate { .. } => Text::GooglePlanInitLate,
            GooglePlanOutcome::WaitsForTerms { .. } => Text::GooglePlanWaitsForTerms,
            GooglePlanOutcome::Failed { kind, .. } => Text::GooglePlanFailure(*kind),
        }
    }
}

/// The card, as the settings screen shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GooglePlanStatus {
    /// Every installation found, in the order looked for.
    pub found: Vec<PathBuf>,
    /// The program in use and how it was picked; none when nothing was
    /// found and nothing chosen.
    pub in_use: Option<(PathBuf, ClaudeCodePick)>,
    /// The chosen file is not there any more. It stays in use.
    pub chosen_missing: bool,
    /// What the last check of the file in use found, in this session.
    pub outcome: Option<GooglePlanOutcome>,
    /// The plan's quota as the last check read it.
    pub quota: Option<AntigravityQuota>,
    /// The program's settings turn AI credits on (Bardo's runs keep them
    /// off).
    pub ai_credits_on: bool,
    /// When the user ticked that they read the terms; none until then.
    pub terms_ticked_at: Option<SystemTime>,
    /// A check of it runs.
    pub checking: bool,
}

impl GooglePlanStatus {
    /// Whether the plan can be offered as a route (#578): a check passed
    /// for the program in use, and the terms are ticked.
    pub fn usable(&self) -> bool {
        self.terms_ticked_at.is_some()
            && self.outcome.as_ref().is_some_and(GooglePlanOutcome::passed)
    }
}

/// What the app keeps for the card in this session. What each file's
/// last check found is the Google route's (`GoogleRouteHandle`), shared
/// with the jobs that check before a plan run (#578).
#[derive(Debug, Default)]
pub(crate) struct GooglePlanCard {
    found: Vec<PathBuf>,
    checking: Vec<PathBuf>,
}

impl GooglePlanCard {
    pub(crate) fn new(agy: &dyn Antigravity) -> Self {
        Self {
            found: agy.find(),
            ..Self::default()
        }
    }

    /// The first installation found, if any.
    pub(crate) fn first_found(&self) -> Option<PathBuf> {
        self.found.first().cloned()
    }
}

/// A check prepared on the UI thread, run off it with
/// [`GooglePlanCheck::run`].
pub struct GooglePlanCheck {
    program: PathBuf,
    agy: Arc<dyn Antigravity>,
    terms_ticked: bool,
}

impl std::fmt::Debug for GooglePlanCheck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GooglePlanCheck")
            .field("program", &self.program)
            .field("terms_ticked", &self.terms_ticked)
            .finish_non_exhaustive()
    }
}

/// How a check ended, for [`Bardo::record_google_plan_check`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GooglePlanChecked {
    pub program: PathBuf,
    pub outcome: GooglePlanOutcome,
    pub quota: Option<AntigravityQuota>,
    pub ai_credits_on: bool,
    /// What the program said when a step failed, for the log.
    pub detail: Option<String>,
}

impl GooglePlanCheck {
    /// The version, the sign-in, who the settings say pays, the models and
    /// the quota, and then, with the terms ticked, one tiny run: each step
    /// only once the one before allows it, so an old version, a missing
    /// sign-in or a key in the settings never makes a run.
    pub fn run(self) -> GooglePlanChecked {
        check(self.agy.as_ref(), &self.program, self.terms_ticked)
    }
}

pub(crate) fn check(
    agy: &dyn Antigravity,
    program: &Path,
    terms_ticked: bool,
) -> GooglePlanChecked {
    check_until(agy, program, terms_ticked, &bardo_domain::Stop::never())
}

/// `check`, whose tiny run is given up while it waits for its turn once
/// `stop` is asked.
pub(crate) fn check_until(
    agy: &dyn Antigravity,
    program: &Path,
    terms_ticked: bool,
    stop: &bardo_domain::Stop,
) -> GooglePlanChecked {
    let mut done = GooglePlanChecked {
        program: program.to_path_buf(),
        outcome: GooglePlanOutcome::Failed {
            version: None,
            kind: AntigravityFailureKind::Failed,
        },
        quota: None,
        ai_credits_on: false,
        detail: None,
    };
    let failed =
        |done: &mut GooglePlanChecked, version, failure: bardo_domain::AntigravityFailure| {
            done.outcome = GooglePlanOutcome::Failed {
                version,
                kind: failure.kind,
            };
            done.detail = Some(failure.detail);
        };
    let version = match agy.version(program) {
        Ok(version) => version,
        Err(failure) => {
            failed(&mut done, None, failure);
            return done;
        }
    };
    if !version.is_supported() {
        done.outcome = GooglePlanOutcome::TooOld { version };
        return done;
    }
    match agy.signed_in(program) {
        Ok(true) => {}
        Ok(false) => {
            done.outcome = GooglePlanOutcome::NotSignedIn { version };
            return done;
        }
        Err(failure) => {
            failed(&mut done, Some(version), failure);
            return done;
        }
    }
    let settings = match agy.settings() {
        Ok(settings) => settings,
        Err(failure) => {
            failed(&mut done, Some(version), failure);
            return done;
        }
    };
    done.ai_credits_on = settings.ai_credits_on;
    let payer = settings.payer();
    if payer != AntigravityPayer::Plan {
        done.outcome = GooglePlanOutcome::NotThePlan { version, payer };
        return done;
    }
    // The quota says where the plan stands even when the run cannot go;
    // a program that cannot say it still runs.
    match agy.quota(program) {
        Ok(quota) => done.quota = Some(quota),
        Err(failure) => {
            tracing::info!("Google AI plan quota not read: {:?}", failure.kind);
        }
    }
    let listed = match agy.models(program) {
        Ok(models) => models,
        Err(failure) => {
            failed(&mut done, Some(version), failure);
            return done;
        }
    };
    let models: Vec<&'static str> = GOOGLE_MODELS
        .into_iter()
        .filter(|model| listed.offers(model))
        .collect();
    let Some(slug) = bardo_ai::gemini_text::MAIN_MODELS
        .iter()
        .find_map(|model| listed.lowest(model))
        .map(str::to_owned)
    else {
        done.outcome = GooglePlanOutcome::NoModel { version };
        return done;
    };
    if !terms_ticked {
        done.outcome = GooglePlanOutcome::WaitsForTerms { version, models };
        return done;
    }
    match agy.tiny_run_until(program, &slug, stop) {
        // A request is never written before the run shows its tools
        // denied (#578): a program that shows them only after a message
        // cannot be given one.
        Ok(report) if !report.init_before_input => {
            done.outcome = GooglePlanOutcome::InitLate { version };
        }
        Ok(report) => {
            done.outcome = GooglePlanOutcome::Passed {
                version,
                models,
                listed,
                report,
            };
        }
        Err(failure) => {
            if failure.kind == AntigravityFailureKind::LimitReached
                && let Ok(quota) = agy.quota(program)
            {
                // Read again after a refusal: it may name the reset.
                done.quota = Some(quota);
            }
            failed(&mut done, Some(version), failure);
        }
    }
    done
}

/// The most of what the program said that goes into the log.
const LOGGED_DETAIL: usize = 500;

/// Why the terms' tick was not changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the choice could not be saved")]
pub struct GooglePlanNotSaved;

/// The Google route as Settings shows it (#578).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoogleRouteView {
    /// Which way Google's text goes first.
    pub first: bardo_domain::ClaudeRoute,
    pub switches: bardo_domain::ClaudeRouteSwitches,
    /// The terms are ticked and a check passed, so the plan can come
    /// first.
    pub plan_ready: bool,
}

/// Why the Google route did not change.
#[derive(Debug, thiserror::Error)]
pub enum GoogleRouteError {
    /// The plan comes first only once the terms are ticked and a check
    /// passed.
    #[error("the Google AI plan is not ready")]
    PlanNotReady,
    #[error(transparent)]
    NotSaved(bardo_domain::RepositoryError),
}

impl GoogleRouteError {
    /// What Settings says.
    pub fn message(&self) -> Text {
        match self {
            GoogleRouteError::PlanNotReady => Text::GoogleRoutePlanNotReady,
            GoogleRouteError::NotSaved(_) => Text::ClaudeRouteNotSaved,
        }
    }
}

impl Bardo {
    /// The Google AI plan's card.
    pub fn google_plan(&self) -> GooglePlanStatus {
        let card = &self.google_plan;
        let in_use = match self.profile.antigravity_path.clone() {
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
        let last = program.and_then(|program| self.claude_route.google.last(program));
        let last = last.as_ref();
        GooglePlanStatus {
            found: card.found.clone(),
            chosen_missing,
            outcome: last.map(|done| done.outcome.clone()),
            quota: last.and_then(|done| done.quota.clone()),
            ai_credits_on: last.is_some_and(|done| done.ai_credits_on),
            terms_ticked_at: self.profile.google_plan_terms_at,
            checking: program.is_some_and(|program| card.checking.contains(program)),
            in_use,
        }
    }

    /// Whether the Google AI plan can be picked as a route (#578): the
    /// terms are ticked and a check of the program in use passed.
    pub fn google_plan_can_be_chosen(&self) -> bool {
        self.google_plan().usable()
    }

    /// Looks for the program again (the card opened, or after an install).
    pub fn find_antigravity(&mut self) {
        self.google_plan.found = self.antigravity.find();
        self.claude_route.google.set_program(
            self.profile
                .antigravity_path
                .clone()
                .or_else(|| self.google_plan.first_found()),
        );
    }

    /// Uses `path` from now on, over whatever is found, and keeps it.
    pub fn choose_antigravity(&mut self, path: PathBuf) -> Result<(), AppError> {
        self.save_antigravity_path(Some(path))
    }

    /// Forgets the chosen file: the first installation found is used.
    pub fn use_found_antigravity(&mut self) -> Result<(), AppError> {
        self.find_antigravity();
        self.save_antigravity_path(None)
    }

    fn save_antigravity_path(&mut self, path: Option<PathBuf>) -> Result<(), AppError> {
        if path == self.profile.antigravity_path {
            return Ok(());
        }
        let updated = UserProfile {
            antigravity_path: path,
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        self.claude_route.google.set_program(
            self.profile
                .antigravity_path
                .clone()
                .or_else(|| self.google_plan.first_found()),
        );
        Ok(())
    }

    /// Ticks or unticks *I read this and want Bardo to use my Google AI
    /// plan*: ticking keeps the date; unticking forgets it, turns the
    /// route off (#578: the Gemini key comes first again and the switch to
    /// the plan is turned off), and a check that passed no longer lets the
    /// route be chosen.
    pub fn tick_google_plan_terms(&mut self, ticked: bool) -> Result<(), GooglePlanNotSaved> {
        if ticked == self.profile.google_plan_terms_at.is_some() {
            return Ok(());
        }
        let mut updated = UserProfile {
            // Whole milliseconds, as the profile store keeps them, so
            // the date read back after a restart is the one shown now.
            google_plan_terms_at: ticked.then(whole_millis_now),
            ..self.profile.clone()
        };
        if !ticked {
            updated.google_route = bardo_domain::ClaudeRoute::ApiKey;
            updated.google_switches.to_plan = false;
        }
        self.profiles
            .save(&updated)
            .map_err(|_| GooglePlanNotSaved)?;
        self.profile = updated;
        let google = &self.claude_route.google;
        google.set_terms(ticked);
        google.set_first(self.profile.google_route);
        google.set_switches(self.profile.google_switches);
        Ok(())
    }

    /// The Google route and its switches (#578), for Settings › Who does the work.
    pub fn google_route(&self) -> GoogleRouteView {
        GoogleRouteView {
            first: self.profile.google_route,
            switches: self.profile.google_switches,
            plan_ready: self.google_plan_can_be_chosen(),
        }
    }

    /// Sends Google's text first by `first` from the next job on, and keeps
    /// it (#578). The plan can come first only once the terms are ticked
    /// and a check of the program in use passed.
    pub fn set_google_route(
        &mut self,
        first: bardo_domain::ClaudeRoute,
    ) -> Result<(), GoogleRouteError> {
        if first == self.profile.google_route {
            return Ok(());
        }
        if first == bardo_domain::ClaudeRoute::Plan && !self.google_plan_can_be_chosen() {
            return Err(GoogleRouteError::PlanNotReady);
        }
        let updated = UserProfile {
            google_route: first,
            ..self.profile.clone()
        };
        self.profiles
            .save(&updated)
            .map_err(GoogleRouteError::NotSaved)?;
        self.profile = updated;
        self.claude_route.google.set_first(first);
        tracing::info!(first = first.google_code(), "Google route changed");
        Ok(())
    }

    /// Turns the Google route's switches on or off, and keeps them (#578).
    /// Either can be on at any time: a switch to a route that cannot write
    /// (no Gemini key saved, no checked plan) simply does not happen.
    pub fn set_google_switches(
        &mut self,
        switches: bardo_domain::ClaudeRouteSwitches,
    ) -> Result<(), GoogleRouteError> {
        if switches == self.profile.google_switches {
            return Ok(());
        }
        let updated = UserProfile {
            google_switches: switches,
            ..self.profile.clone()
        };
        self.profiles
            .save(&updated)
            .map_err(GoogleRouteError::NotSaved)?;
        self.profile = updated;
        self.claude_route.google.set_switches(switches);
        tracing::info!(
            to_plan = switches.to_plan,
            to_key = switches.to_key,
            "Google route switches changed"
        );
        Ok(())
    }

    /// The day the terms were ticked, on this computer's calendar.
    pub fn google_plan_terms_day(&self, at: SystemTime) -> String {
        self.catalog
            .date_here(&bardo_domain::local_time(at, &self.zone))
    }

    /// The quota's lines as the card says them: each bucket with what is
    /// left and when it fills again, as far as the program said.
    pub fn google_plan_quota_lines(&self) -> Vec<(bool, String)> {
        let Some(quota) = self.google_plan().quota else {
            return Vec::new();
        };
        quota
            .buckets
            .iter()
            .map(|bucket| {
                let name = if bucket.name.is_empty() {
                    self.catalog.get(Text::GooglePlanQuotaUnnamed).into_owned()
                } else {
                    bucket.name.clone()
                };
                let left = bucket.remaining_percent.map(|percent| percent.to_string());
                let time = bucket.resets_at.map(|at| self.claude_limit_resets(at));
                let text = match (&left, &time) {
                    (Some(left), Some(time)) => self.catalog.format(
                        Text::GooglePlanQuotaLeftResets,
                        &[("name", &name), ("percent", left), ("time", time)],
                    ),
                    (Some(left), None) => self.catalog.format(
                        Text::GooglePlanQuotaLeft,
                        &[("name", &name), ("percent", left)],
                    ),
                    (None, Some(time)) => self.catalog.format(
                        Text::GooglePlanQuotaResets,
                        &[("name", &name), ("time", time)],
                    ),
                    (None, None) => self
                        .catalog
                        .format(Text::GooglePlanQuotaUnknown, &[("name", &name)]),
                };
                (bucket.remaining_percent == Some(0), text)
            })
            .collect()
    }

    /// Prepares a check of the program in use; none when there is none or
    /// that file's check already runs.
    pub fn google_plan_check(&mut self) -> Option<GooglePlanCheck> {
        let (program, _) = self.google_plan().in_use?;
        if self.google_plan.checking.contains(&program) {
            return None;
        }
        self.google_plan.checking.push(program.clone());
        Some(GooglePlanCheck {
            program,
            agy: Arc::clone(&self.antigravity),
            terms_ticked: self.profile.google_plan_terms_at.is_some(),
        })
    }

    /// Keeps what a check found, for the file it checked.
    pub fn record_google_plan_check(&mut self, checked: GooglePlanChecked) {
        if let Some(detail) = &checked.detail {
            let detail: String = self
                .redactor()
                .redact(detail)
                .chars()
                .take(LOGGED_DETAIL)
                .collect();
            tracing::warn!(
                outcome = ?checked.outcome,
                "Google AI plan check of {}: {detail}",
                checked.program.display()
            );
        }
        if let GooglePlanOutcome::Passed { report, .. } = &checked.outcome {
            tracing::info!(
                init_before_input = report.init_before_input,
                tools = report.tools.len(),
                "Google AI plan check passed"
            );
        }
        self.google_plan
            .checking
            .retain(|program| *program != checked.program);
        self.claude_route.google.record(checked);
    }
}

/// Now, cut to whole milliseconds since the Unix epoch.
fn whole_millis_now() -> SystemTime {
    let since = bardo_domain::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(since.as_millis() as u64)
}

#[cfg(test)]
pub(crate) mod testing {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use bardo_domain::{
        AntigravityFailure, AntigravitySettings, GeneratedText, Provider, ProviderFailure,
        QuotaBucket, Stop, TextRequest, TokenUsage,
    };

    use super::*;

    /// What one fake program answers, from the scenarios of
    /// `crates/ai/tests/fixtures/google-plan`.
    #[derive(Debug, Clone)]
    pub(crate) struct Answers {
        pub version: Result<AntigravityVersion, AntigravityFailureKind>,
        pub signed_in: Result<bool, AntigravityFailureKind>,
        pub models: Result<Vec<&'static str>, AntigravityFailureKind>,
        pub quota: Result<AntigravityQuota, AntigravityFailureKind>,
        pub run: Result<(), AntigravityFailureKind>,
        /// Whether the tiny run showed `init` before its message.
        pub init_before_input: bool,
    }

    impl Answers {
        pub(crate) fn signed_in() -> Self {
            Self {
                version: Ok(AntigravityVersion::new(1, 5, 30)),
                signed_in: Ok(true),
                models: Ok(vec![
                    "gemini-4-neon-low",
                    "gemini-4-neon-high",
                    "gemini-4-carbon-high",
                ]),
                quota: Ok(AntigravityQuota {
                    buckets: vec![QuotaBucket {
                        name: "Gemini 4 Neon".into(),
                        remaining_percent: Some(62),
                        resets_at: None,
                    }],
                }),
                run: Ok(()),
                init_before_input: true,
            }
        }
    }

    /// Programs that answer as told, the settings file, and what was asked.
    #[derive(Default)]
    pub(crate) struct FakeAntigravity {
        pub found: Mutex<Vec<PathBuf>>,
        pub answers: Mutex<HashMap<PathBuf, Answers>>,
        pub settings: Mutex<AntigravitySettings>,
        pub asked: Mutex<Vec<(String, PathBuf)>>,
        /// What the next plan writes fail with, in order; then they answer.
        pub write_failures: Mutex<std::collections::VecDeque<ProviderFailure>>,
        /// The slug and model of each plan write.
        pub written: Mutex<Vec<(String, String)>>,
    }

    impl FakeAntigravity {
        pub(crate) fn answer(&self, program: &Path, answers: Answers) {
            self.answers
                .lock()
                .unwrap()
                .insert(program.to_path_buf(), answers);
        }

        fn answers(&self, call: &str, program: &Path) -> Result<Answers, AntigravityFailure> {
            self.asked
                .lock()
                .unwrap()
                .push((call.to_owned(), program.to_path_buf()));
            self.answers
                .lock()
                .unwrap()
                .get(program)
                .cloned()
                .ok_or_else(|| AntigravityFailure::new(AntigravityFailureKind::Missing, ""))
        }

        pub(crate) fn failing(&self, failure: ProviderFailure) {
            self.write_failures.lock().unwrap().push_back(failure);
        }

        pub(crate) fn written(&self) -> Vec<(String, String)> {
            self.written.lock().unwrap().clone()
        }

        pub(crate) fn calls(&self) -> Vec<String> {
            self.asked
                .lock()
                .unwrap()
                .iter()
                .map(|(call, _)| call.clone())
                .collect()
        }
    }

    fn fail(kind: AntigravityFailureKind) -> AntigravityFailure {
        AntigravityFailure::new(kind, "said")
    }

    impl Antigravity for FakeAntigravity {
        fn find(&self) -> Vec<PathBuf> {
            self.found.lock().unwrap().clone()
        }

        fn version(&self, program: &Path) -> Result<AntigravityVersion, AntigravityFailure> {
            self.answers("version", program)?.version.map_err(fail)
        }

        fn signed_in(&self, program: &Path) -> Result<bool, AntigravityFailure> {
            self.answers("signed_in", program)?.signed_in.map_err(fail)
        }

        fn settings(&self) -> Result<AntigravitySettings, AntigravityFailure> {
            Ok(self.settings.lock().unwrap().clone())
        }

        fn models(&self, program: &Path) -> Result<AntigravityModels, AntigravityFailure> {
            let slugs = self.answers("models", program)?.models.map_err(fail)?;
            Ok(AntigravityModels {
                slugs: slugs.into_iter().map(String::from).collect(),
            })
        }

        fn quota(&self, program: &Path) -> Result<AntigravityQuota, AntigravityFailure> {
            self.answers("quota", program)?.quota.map_err(fail)
        }

        fn tiny_run(
            &self,
            program: &Path,
            slug: &str,
        ) -> Result<TinyRunReport, AntigravityFailure> {
            let answers = self.answers(&format!("run {slug}"), program)?;
            answers.run.map_err(fail)?;
            Ok(TinyRunReport {
                init_before_input: answers.init_before_input,
                tools: vec!["read_file".into()],
                conversation: Some("c1".into()),
            })
        }

        fn write(
            &self,
            program: &Path,
            slug: &str,
            model: &str,
            request: &TextRequest,
            _stop: &Stop,
        ) -> Result<GeneratedText, ProviderFailure> {
            self.asked
                .lock()
                .unwrap()
                .push((format!("write {slug}"), program.to_path_buf()));
            self.written
                .lock()
                .unwrap()
                .push((slug.to_owned(), model.to_owned()));
            if let Some(failure) = self.write_failures.lock().unwrap().pop_front() {
                return Err(failure);
            }
            Ok(GeneratedText {
                text: format!("plan: {}", request.prompt),
                model: model.to_owned(),
                usage: TokenUsage {
                    input_tokens: 5_000,
                    cached_input_tokens: 0,
                    output_tokens: 100,
                },
                provider: Provider::GooglePlan,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{Answers, FakeAntigravity};
    use super::*;
    use bardo_domain::AntigravitySettings;

    fn agy(program: &Path, answers: Answers) -> FakeAntigravity {
        let fake = FakeAntigravity::default();
        fake.answer(program, answers);
        fake
    }

    #[test]
    fn a_signed_in_plan_passes_only_with_the_terms_ticked() {
        let program = PathBuf::from("/bin/agy");
        let fake = agy(&program, Answers::signed_in());
        let waits = check(&fake, &program, false);
        assert_eq!(
            waits.outcome,
            GooglePlanOutcome::WaitsForTerms {
                version: AntigravityVersion::new(1, 5, 30),
                models: vec!["gemini-4-neon", "gemini-4-carbon"],
            }
        );
        // Nothing reached Google: no run was made.
        assert!(!fake.calls().iter().any(|call| call.starts_with("run")));
        assert_eq!(waits.quota.unwrap().buckets[0].remaining_percent, Some(62));

        let passed = check(&fake, &program, true);
        assert!(passed.outcome.passed());
        assert!(fake.calls().contains(&"run gemini-4-neon-low".to_owned()));
    }

    #[test]
    fn each_state_stops_before_the_run() {
        let program = PathBuf::from("/bin/agy");
        let mut old = Answers::signed_in();
        old.version = Ok(AntigravityVersion::new(1, 5, 21));
        let fake = agy(&program, old);
        assert!(matches!(
            check(&fake, &program, true).outcome,
            GooglePlanOutcome::TooOld { .. }
        ));
        assert_eq!(fake.calls(), ["version"]);

        let mut out = Answers::signed_in();
        out.signed_in = Ok(false);
        let fake = agy(&program, out);
        assert!(matches!(
            check(&fake, &program, true).outcome,
            GooglePlanOutcome::NotSignedIn { .. }
        ));
        assert_eq!(fake.calls(), ["version", "signed_in"]);

        let fake = agy(&program, Answers::signed_in());
        *fake.settings.lock().unwrap() = AntigravitySettings {
            model_provider: Some("gemini".into()),
            ..AntigravitySettings::default()
        };
        assert_eq!(
            check(&fake, &program, true).outcome,
            GooglePlanOutcome::NotThePlan {
                version: AntigravityVersion::new(1, 5, 30),
                payer: AntigravityPayer::Key
            }
        );
        *fake.settings.lock().unwrap() = AntigravitySettings {
            cloud_project: true,
            ..AntigravitySettings::default()
        };
        assert!(matches!(
            check(&fake, &program, true).outcome,
            GooglePlanOutcome::NotThePlan {
                payer: AntigravityPayer::CloudProject,
                ..
            }
        ));
        assert!(!fake.calls().iter().any(|call| call.starts_with("run")));

        let mut no_model = Answers::signed_in();
        no_model.models = Ok(vec!["gemini-3.8-flash-low", "claude-opus-5-5-low"]);
        let fake = agy(&program, no_model);
        assert!(matches!(
            check(&fake, &program, true).outcome,
            GooglePlanOutcome::NoModel { .. }
        ));
        assert!(!fake.calls().iter().any(|call| call.starts_with("run")));
    }

    #[test]
    fn ai_credits_on_are_a_fact_and_not_a_stop() {
        let program = PathBuf::from("/bin/agy");
        let fake = agy(&program, Answers::signed_in());
        *fake.settings.lock().unwrap() = AntigravitySettings {
            ai_credits_on: true,
            ..AntigravitySettings::default()
        };
        let done = check(&fake, &program, true);
        assert!(done.outcome.passed());
        assert!(done.ai_credits_on);
    }

    #[test]
    fn a_run_whose_tools_are_not_denied_fails_the_check() {
        let program = PathBuf::from("/bin/agy");
        let mut loose = Answers::signed_in();
        loose.run = Err(AntigravityFailureKind::ToolsNotDenied);
        let fake = agy(&program, loose);
        assert_eq!(
            check(&fake, &program, true).outcome,
            GooglePlanOutcome::Failed {
                version: Some(AntigravityVersion::new(1, 5, 30)),
                kind: AntigravityFailureKind::ToolsNotDenied
            }
        );
    }

    #[test]
    fn a_quota_that_cannot_be_read_does_not_stop_the_check() {
        let program = PathBuf::from("/bin/agy");
        let mut answers = Answers::signed_in();
        answers.quota = Err(AntigravityFailureKind::Failed);
        let fake = agy(&program, answers);
        let done = check(&fake, &program, true);
        assert!(done.outcome.passed());
        assert_eq!(done.quota, None);
    }

    #[test]
    fn a_limit_refusal_reads_the_quota_again() {
        let program = PathBuf::from("/bin/agy");
        let mut answers = Answers::signed_in();
        answers.run = Err(AntigravityFailureKind::LimitReached);
        let fake = agy(&program, answers);
        let done = check(&fake, &program, true);
        assert!(matches!(
            done.outcome,
            GooglePlanOutcome::Failed {
                kind: AntigravityFailureKind::LimitReached,
                ..
            }
        ));
        assert_eq!(
            fake.calls().iter().filter(|call| *call == "quota").count(),
            2
        );
    }

    mod card {
        use bardo_storage::MemorySecretStore;

        use super::*;
        use crate::{Providers, Repositories, testing as app_testing};

        struct Harness {
            db: Arc<bardo_storage::Database>,
            agy: Arc<FakeAntigravity>,
            folder: PathBuf,
        }

        impl Harness {
            fn new() -> Self {
                let folder = std::env::temp_dir()
                    .join(format!("bardo-google-plan-{}", uuid::Uuid::new_v4()));
                std::fs::create_dir_all(&folder).unwrap();
                Self {
                    db: Arc::new(bardo_storage::Database::open_in_memory().unwrap()),
                    agy: Arc::default(),
                    folder,
                }
            }

            fn installed(&self, name: &str, answers: Answers) -> PathBuf {
                let path = self.folder.join(name);
                std::fs::write(&path, b"").unwrap();
                self.agy.answer(&path, answers);
                path
            }

            fn start(&self) -> Bardo {
                let repositories = Repositories::shared(
                    Arc::clone(&self.db),
                    Arc::new(MemorySecretStore::default()),
                );
                let providers = Providers {
                    antigravity: Arc::clone(&self.agy) as _,
                    ..app_testing::providers()
                };
                Bardo::start(repositories, providers, Some("en-US")).unwrap()
            }
        }

        impl Drop for Harness {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.folder);
            }
        }

        fn checked(app: &mut Bardo) -> GooglePlanStatus {
            let check = app.google_plan_check().expect("something to check");
            assert!(app.google_plan_check().is_none(), "one check at a time");
            app.record_google_plan_check(check.run());
            app.google_plan()
        }

        #[test]
        fn nothing_found_has_nothing_to_check() {
            let h = Harness::new();
            let mut app = h.start();
            let status = app.google_plan();
            assert_eq!(status.in_use, None);
            assert!(!status.usable());
            assert!(app.google_plan_check().is_none());
        }

        #[test]
        fn the_route_needs_the_tick_and_unticking_turns_it_off() {
            let h = Harness::new();
            let found = h.installed("agy.exe", Answers::signed_in());
            *h.agy.found.lock().unwrap() = vec![found.clone()];
            let mut app = h.start();
            assert_eq!(
                app.google_plan().in_use,
                Some((found, ClaudeCodePick::Found))
            );

            let status = checked(&mut app);
            assert!(matches!(
                status.outcome,
                Some(GooglePlanOutcome::WaitsForTerms { .. })
            ));
            assert!(!app.google_plan_can_be_chosen());

            app.tick_google_plan_terms(true).unwrap();
            let ticked = app
                .google_plan()
                .terms_ticked_at
                .expect("kept with its date");
            let status = checked(&mut app);
            assert!(status.usable(), "{status:?}");
            assert!(app.google_plan_can_be_chosen());
            assert_eq!(
                app.google_plan_quota_lines(),
                [(false, "Gemini 4 Neon: 62% left".to_owned())]
            );

            // Kept across a restart, with its date.
            let mut app = h.start();
            assert_eq!(app.google_plan().terms_ticked_at, Some(ticked));

            app.tick_google_plan_terms(false).unwrap();
            assert_eq!(app.google_plan().terms_ticked_at, None);
            assert!(!app.google_plan_can_be_chosen());
        }

        /// An app writing Google's text with the plan's box ticked and a
        /// check passed.
        fn ready(h: &Harness) -> Bardo {
            let found = h.installed("agy.exe", Answers::signed_in());
            *h.agy.found.lock().unwrap() = vec![found];
            let mut app = h.start();
            app.tick_google_plan_terms(true).unwrap();
            checked(&mut app);
            app
        }

        #[test]
        fn the_google_route_starts_on_the_key_and_takes_the_plan_once_it_is_ready() {
            use bardo_domain::{ClaudeRoute, ClaudeRouteSwitches};

            let h = Harness::new();
            let found = h.installed("agy.exe", Answers::signed_in());
            *h.agy.found.lock().unwrap() = vec![found];
            let mut app = h.start();
            let view = app.google_route();
            assert_eq!(view.first, ClaudeRoute::ApiKey);
            assert_eq!(view.switches, ClaudeRouteSwitches::default());
            assert!(!view.plan_ready);
            assert!(matches!(
                app.set_google_route(ClaudeRoute::Plan),
                Err(GoogleRouteError::PlanNotReady)
            ));

            app.tick_google_plan_terms(true).unwrap();
            checked(&mut app);
            assert!(app.google_route().plan_ready);
            app.set_google_route(ClaudeRoute::Plan).unwrap();
            let both = ClaudeRouteSwitches {
                to_plan: true,
                to_key: true,
            };
            app.set_google_switches(both).unwrap();

            // Kept across a restart.
            let mut app = h.start();
            let view = app.google_route();
            assert_eq!(view.first, ClaudeRoute::Plan);
            assert_eq!(view.switches, both);
            assert_eq!(app.claude_route.google.first(), ClaudeRoute::Plan);

            // Unticking the terms sends the text back to the key and turns
            // the switch to the plan off; the other switch stays.
            app.tick_google_plan_terms(false).unwrap();
            let view = app.google_route();
            assert_eq!(view.first, ClaudeRoute::ApiKey);
            assert_eq!(
                view.switches,
                ClaudeRouteSwitches {
                    to_plan: false,
                    to_key: true,
                }
            );
            assert_eq!(app.claude_route.google.first(), ClaudeRoute::ApiKey);
        }

        fn failed_job(app: &Bardo, failure: bardo_domain::JobFailure) -> bardo_domain::Job {
            let mut job =
                bardo_domain::Job::new(app.profile().id, bardo_domain::JobKind::Countdown, "{}");
            job.start(SystemTime::now()).unwrap();
            job.fail_attempt(failure, SystemTime::now(), &Default::default())
                .unwrap();
            job
        }

        #[test]
        fn a_job_the_google_route_stopped_offers_the_other_google_route() {
            use bardo_domain::{
                ClaudeRoute, JobFailure, JobFailureKind, LimitReason, Provider, TextProvider,
            };

            let h = Harness::new();
            let mut app = ready(&h);
            let resets_at = SystemTime::now() + std::time::Duration::from_secs(3_600);
            let limit = JobFailure::new(JobFailureKind::Unexpected, "quota").stopped_by_google(
                LimitReason::PlanLimit {
                    resets_at: Some(resets_at),
                },
            );
            let job = failed_job(&app, limit);
            // Nothing while Claude writes.
            assert!(app.claude_route_offer(&job).is_none());

            app.save_provider_key(Provider::Gemini, "AIzaSyBardoTestKey00000000000000000000")
                .unwrap();
            app.set_text_provider(TextProvider::Google).unwrap();
            let offer = app.claude_route_offer(&job).unwrap();
            assert_eq!(offer.other, Some(ClaudeRoute::ApiKey));
            assert_eq!(offer.plan, Provider::GooglePlan);
            assert!(offer.waits_for_reset);
            assert_eq!(
                offer
                    .resets_at
                    .map(|at| at.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs()),
                Some(
                    resets_at
                        .duration_since(SystemTime::UNIX_EPOCH)
                        .unwrap()
                        .as_secs()
                )
            );

            // Used-up Gemini credits offer the plan while it is ready.
            let credits = failed_job(
                &app,
                JobFailure::new(JobFailureKind::GeminiCreditsUsedUp, "depleted"),
            );
            let offer = app.claude_route_offer(&credits).unwrap();
            assert_eq!(offer.other, Some(ClaudeRoute::Plan));
            assert!(!offer.waits_for_reset);
            app.tick_google_plan_terms(false).unwrap();
            let offer = app.claude_route_offer(&credits).unwrap();
            assert_eq!(offer.other, None, "no plan without the terms");
        }

        #[test]
        fn a_chosen_file_wins_is_kept_and_is_never_replaced() {
            let h = Harness::new();
            let found = h.installed("found.exe", Answers::signed_in());
            let chosen = h.installed("chosen.exe", Answers::signed_in());
            *h.agy.found.lock().unwrap() = vec![found.clone()];
            let mut app = h.start();
            app.choose_antigravity(chosen.clone()).unwrap();
            assert_eq!(
                app.google_plan().in_use,
                Some((chosen.clone(), ClaudePlanPick::Chosen))
            );
            let app2 = h.start();
            assert_eq!(
                app2.google_plan().in_use,
                Some((chosen.clone(), ClaudePlanPick::Chosen))
            );

            std::fs::remove_file(&chosen).unwrap();
            let status = app.google_plan();
            assert!(status.chosen_missing);
            assert_eq!(status.in_use, Some((chosen, ClaudePlanPick::Chosen)));

            app.use_found_antigravity().unwrap();
            assert_eq!(
                app.google_plan().in_use,
                Some((found, ClaudePlanPick::Found))
            );
        }

        use crate::ClaudeCodePick as ClaudePlanPick;
    }
}
