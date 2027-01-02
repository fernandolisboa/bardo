//! What only a QA build does besides answering from recordings
//! (`docs/spec/ai-qa.md`): its clock can be moved, and the page a sign-in
//! opens goes to the run's folder, where `bardo-e2e consent` answers it as
//! the network's page would. An export can also be made to wait part-way
//! (`bardo-e2e hold-export`), as a slow disk would.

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

/// The run's file with how many networks the next export writes before it
/// waits. The export that waits takes it: the next one does not.
#[cfg(feature = "qa-replay")]
pub const HELD_EXPORT_FILE: &str = "hold-export.txt";

/// Keeps an export that wrote `done` networks waiting where the run asked,
/// until `stops` or two minutes went by. Nothing in a build a user gets.
pub(crate) fn hold_export(done: usize, stops: impl Fn() -> bool) {
    #[cfg(feature = "qa-replay")]
    if let Some(folder) = std::env::var_os(bardo_replay::FOLDER_VARIABLE) {
        let file = std::path::Path::new(&folder).join(HELD_EXPORT_FILE);
        let asked = std::fs::read_to_string(&file).ok();
        if asked.and_then(|text| text.trim().parse().ok()) == Some(done)
            && std::fs::remove_file(&file).is_ok()
        {
            let end = std::time::Instant::now() + std::time::Duration::from_secs(120);
            while !stops() && std::time::Instant::now() < end {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
    }
    let _ = (done, stops);
}
