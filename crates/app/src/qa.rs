//! What only a QA build does besides answering from recordings
//! (`docs/spec/ai-qa.md`): its clock can be moved, and the page a sign-in
//! opens goes to the run's folder, where `bardo-e2e consent` answers it as
//! the network's page would.

/// The run's file with the page of the last sign-in begun.
#[cfg(feature = "qa-replay")]
pub const CONSENT_FILE: &str = "consent.txt";

/// Called once, before anything reads the time.
pub fn start_qa() {
    #[cfg(feature = "qa-replay")]
    bardo_domain::move_clock_by(bardo_replay::clock_ahead);
}

/// Whether the run takes the sign-in's page in place of the browser. Never
/// in a build a user gets.
pub fn takes_consent(url: &str) -> bool {
    #[cfg(feature = "qa-replay")]
    if let Some(folder) = std::env::var_os(bardo_replay::FOLDER_VARIABLE)
        && folder != bardo_replay::NETWORK
    {
        return std::fs::write(std::path::Path::new(&folder).join(CONSENT_FILE), url).is_ok();
    }
    let _ = url;
    false
}
