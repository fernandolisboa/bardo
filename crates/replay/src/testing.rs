//! For the tests of the crates that answer from recordings: which wire a
//! process uses is decided once, from its environment, so each such test
//! runs its body in a process of its own.

use std::path::Path;
use std::process::Command;

use crate::{Library, Report, pack, report};

/// Runs `body` in a child of this test binary, where `cassettes` of the
/// repository are played, and reports what came of them. `test` is the
/// name of the calling test, which the child runs alone; the child gets
/// `None`.
///
/// # Panics
///
/// When the child fails, or the cassettes cannot be packed.
pub fn replayed(test: &str, cassettes: &[&str], body: impl FnOnce()) -> Option<Report> {
    if std::env::var_os(crate::FOLDER_VARIABLE).is_some() {
        body();
        return None;
    }
    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let folder = std::env::temp_dir().join(format!("bardo-replay-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let library = Library::read(root).expect("the repository's cassettes");
    let wanted: Vec<String> = cassettes.iter().map(|id| (*id).to_owned()).collect();
    pack(&library, &wanted, &folder).expect("the cassettes pack");
    let run = Command::new(std::env::current_exe().expect("this test"))
        .args([test, "--exact", "--nocapture"])
        .env(crate::FOLDER_VARIABLE, &folder)
        .output()
        .expect("the child starts");
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success() && said.contains("1 passed"),
        "{said}\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let report = report(&folder).expect("the run's report");
    let _ = std::fs::remove_dir_all(&folder);
    Some(report)
}
