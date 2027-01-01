//! What a QA run does to the computer around Bardo, on a throwaway machine
//! only: a Bardo that starts over. Without `BARDO_QA_CASSETTES`, which only
//! a run sets, it does nothing.

use anyhow::{Context as _, ensure};
use bardo_storage::DataPaths;
use serde_json::{Value, json};

fn in_a_run() -> anyhow::Result<()> {
    ensure!(
        std::env::var_os("BARDO_QA_CASSETTES").is_some(),
        "this changes the computer: only in a QA run (BARDO_QA_CASSETTES)"
    );
    Ok(())
}

/// Takes all of Bardo's data away, as on a computer it was never on. The
/// projects' folders and what is in the keychain stay: another copy's.
pub fn start_over() -> anyhow::Result<Value> {
    in_a_run()?;
    let paths = DataPaths::local_default()?;
    let data = paths.database.parent().context("no data folder")?;
    for folder in [data, paths.local.as_path()] {
        if folder.exists() {
            std::fs::remove_dir_all(folder)
                .with_context(|| format!("removing {}", folder.display()))?;
        }
    }
    Ok(json!({ "removed": [data, &paths.local] }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_happens_outside_a_run() {
        assert!(std::env::var_os("BARDO_QA_CASSETTES").is_none());
        assert!(start_over().is_err());
    }
}
