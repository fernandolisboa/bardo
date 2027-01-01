//! What `bardo-e2e` shares with the tests of the interface crate: the
//! showcase's data ([`seed`]), which they draw every screen with (#866).

use std::time::{Duration, Instant};

use anyhow::{Context as _, bail};
use bardo_app::Bardo;
use bardo_domain::JobId;
use serde_json::{Value, json};

pub mod capture_seed;
pub mod files;
pub mod measure;
pub mod seed;

/// How long a job may take before the command gives up on it.
pub const JOB_PATIENCE: Duration = Duration::from_secs(300);

/// Waits for `job` to end; how it ended.
pub fn wait_for(bardo: &Bardo, id: JobId) -> anyhow::Result<Value> {
    let deadline = Instant::now() + JOB_PATIENCE;
    loop {
        let job = bardo
            .jobs()
            .into_iter()
            .find(|job| job.id() == id)
            .context("the job went missing")?;
        if !job.state().is_active() {
            return Ok(json!({
                "state": job.state().code(),
                "failure": job.failure().map(|failure| format!("{failure:?}")),
            }));
        }
        if Instant::now() > deadline {
            bail!("the job did not end within {JOB_PATIENCE:?}");
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}
