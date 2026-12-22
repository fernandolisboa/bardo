use std::cell::{Cell, RefCell};

use super::*;
use crate::github::Author;

const COMMIT: &str = "c0ffee";
const MANIFEST: &str = "[workspace.package]\nversion = \"0.9.0\"\n";

/// GitHub as far as a release sees it, with the ways it has failed.
#[derive(Default)]
struct Fake {
    releases: RefCell<Vec<Release>>,
    tags: RefCell<Vec<(String, String)>>,
    files: Vec<(&'static str, &'static str, String)>,
    next: Cell<u64>,
    /// How many of the next calls of each kind answer 500, and whether
    /// they do their work all the same.
    failing: RefCell<Vec<(&'static str, bool)>>,
    /// What an upload stores in place of the file.
    corrupt: Cell<bool>,
    /// A status `publish` always answers.
    refuses: Cell<Option<u16>>,
    writes: Cell<u32>,
}

impl Fake {
    fn with_published(tag: &str, commit: &str) -> Self {
        let fake = Self::default();
        fake.releases.borrow_mut().push(release(1, tag, false));
        fake.tags.borrow_mut().push((tag.into(), commit.into()));
        fake.next.set(1);
        fake
    }

    fn fail(self, call: &'static str, works: bool) -> Self {
        self.failing.borrow_mut().push((call, works));
        self
    }

    fn call(&self, name: &str, work: impl FnOnce()) -> Result<(), ApiError> {
        self.writes.set(self.writes.get() + 1);
        let mut failing = self.failing.borrow_mut();
        let Some(at) = failing.iter().position(|(call, _)| *call == name) else {
            work();
            return Ok(());
        };
        if failing.remove(at).1 {
            work();
        }
        Err(ApiError::Status(500, "Server Error".into()))
    }

    fn id(&self) -> u64 {
        self.next.set(self.next.get() + 1);
        self.next.get()
    }

    fn of(&self, tag: &str) -> Vec<Release> {
        let all = self.releases.borrow();
        all.iter().filter(|r| r.tag_name == tag).cloned().collect()
    }
}

fn release(id: u64, tag: &str, draft: bool) -> Release {
    Release {
        id,
        tag_name: tag.into(),
        draft,
        prerelease: false,
        author: Author {
            login: WORKFLOW.into(),
        },
        assets: Vec::new(),
    }
}

impl GitHub for Fake {
    fn releases(&self) -> Result<Vec<Release>, ApiError> {
        Ok(self.releases.borrow().clone())
    }
    fn release(&self, id: u64) -> Result<Release, ApiError> {
        let all = self.releases.borrow();
        all.iter()
            .find(|r| r.id == id)
            .cloned()
            .ok_or(ApiError::Status(404, String::new()))
    }
    fn latest_tag(&self) -> Result<Option<String>, ApiError> {
        let all = self.releases.borrow();
        Ok(all
            .iter()
            .rev()
            .find(|r| !r.draft)
            .map(|r| r.tag_name.clone()))
    }
    fn tag_commit(&self, tag: &str) -> Result<Option<String>, ApiError> {
        let tags = self.tags.borrow();
        Ok(tags.iter().find(|(t, _)| t == tag).map(|(_, c)| c.clone()))
    }
    fn file(&self, path: &str, reference: &str) -> Result<String, ApiError> {
        self.files
            .iter()
            .find(|(p, r, _)| *p == path && *r == reference)
            .map(|(_, _, text)| text.clone())
            .ok_or(ApiError::Status(404, format!("{path}@{reference}")))
    }
    fn create_draft(
        &self,
        tag: &str,
        _: Option<&str>,
        _: &str,
        _: &str,
    ) -> Result<Release, ApiError> {
        let made = release(self.id(), tag, true);
        self.call("create", || self.releases.borrow_mut().push(made.clone()))?;
        Ok(made)
    }
    fn delete_release(&self, id: u64) -> Result<(), ApiError> {
        self.call("delete", || {
            self.releases.borrow_mut().retain(|r| r.id != id);
        })
    }
    fn upload(&self, release: u64, name: &str, path: &Path) -> Result<(), ApiError> {
        let mut releases = self.releases.borrow_mut();
        let release = releases.iter_mut().find(|r| r.id == release).unwrap();
        if release.assets.iter().any(|a| a.name == name) {
            return Err(ApiError::Status(422, "already_exists".into()));
        }
        // A failed upload that "worked" left a broken file with the name.
        let broken = self.failing.borrow().contains(&("upload", true));
        let id = self.id();
        self.call("upload", || {
            release.assets.push(Asset {
                id,
                name: name.into(),
                state: if broken { "starter" } else { "uploaded" }.into(),
                size: fs::metadata(path).unwrap().len(),
                digest: Some(if self.corrupt.get() {
                    "sha256:0000".into()
                } else {
                    format!("sha256:{}", sha256_file(path).unwrap())
                }),
            });
        })
    }
    fn delete_asset(&self, id: u64) -> Result<(), ApiError> {
        self.call("delete_asset", || {
            for release in self.releases.borrow_mut().iter_mut() {
                release.assets.retain(|a| a.id != id);
            }
        })
    }
    fn publish(&self, id: u64, tag: &str, commit: &str) -> Result<(), ApiError> {
        if let Some(status) = self.refuses.get() {
            return Err(ApiError::Status(status, String::new()));
        }
        self.call("publish", || {
            let mut releases = self.releases.borrow_mut();
            releases.iter_mut().find(|r| r.id == id).unwrap().draft = false;
            self.tags.borrow_mut().push((tag.into(), commit.into()));
        })
    }
}

fn logs(text: &str) -> Logs {
    Logs {
        portuguese: text.into(),
        english: text.into(),
    }
}

const RELEASED: &str =
    "## Unreleased\n\n- new (#9)\n\n## 0.9.0\n\n- a (#5)\n\n## 0.8.0\n\n- b (#4)\n";
const READY: &str = "## 0.10.0\n\n- new (#9)\n\n## 0.9.0\n\n- a (#5)\n";

fn after_0_9_0() -> Fake {
    let mut fake = Fake::with_published("v0.9.0", "0ld");
    for log in [PORTUGUESE, ENGLISH] {
        let at_tag = "## 0.9.0\n\n- a (#5)\n\n## 0.8.0\n\n- b (#4)\n";
        fake.files.push((log, "v0.9.0", at_tag.into()));
    }
    fake.files.push(("Cargo.toml", "base", MANIFEST.into()));
    fake
}

#[test]
fn an_ordinary_merge_publishes_nothing() {
    let plan = plan(&after_0_9_0(), &logs(RELEASED), "0.9.0", COMMIT, None).unwrap();
    assert_eq!(plan, Plan::Leave("0.9.0 is already released".into()));
}

#[test]
fn a_new_version_is_published() {
    let fake = after_0_9_0();
    let plan = |base| plan(&fake, &logs(READY), "0.10.0", COMMIT, base).unwrap();
    assert_eq!(plan(None), Plan::Publish);
    assert_eq!(plan(Some("base")), Plan::Publish);
}

#[test]
fn an_entry_under_a_released_version_is_named() {
    let late = RELEASED.replace("- a (#5)", "- a (#5)\n- late (#7)");
    let error = plan(&after_0_9_0(), &logs(&late), "0.9.0", COMMIT, None).unwrap_err();
    assert!(error.to_string().contains("#7 under `## 0.9.0`"), "{error}");
}

#[test]
fn a_late_entry_is_still_named_when_the_next_version_is_raised() {
    let late = READY.replace("- a (#5)", "- a (#5)\n- late (#7)");
    let fake = after_0_9_0();
    let error = plan(&fake, &logs(&late), "0.10.0", COMMIT, Some("base")).unwrap_err();
    assert!(error.to_string().contains("#7 under `## 0.9.0`"), "{error}");
}

#[test]
fn a_version_waits_for_its_entries() {
    let fake = after_0_9_0();
    let log = logs("## Unreleased\n\n- more (#10)\n\n## 0.10.0\n\n- new (#9)\n");
    // On main, a merge that came after a release that failed.
    let left = plan(&fake, &log, "0.10.0", COMMIT, None).unwrap();
    assert!(matches!(left, Plan::Leave(why) if why.contains("move them under `## 0.10.0`")));
    // The pull request that raises the version.
    assert!(plan(&fake, &log, "0.10.0", COMMIT, Some("base")).is_err());
}

#[test]
fn a_version_must_have_its_section_and_go_up() {
    let fake = after_0_9_0();
    assert!(plan(&fake, &logs(RELEASED), "0.10.0", COMMIT, None).is_err());
    let older = logs("## 0.8.9\n\n- x (#1)\n");
    let error = plan(&fake, &older, "0.8.9", COMMIT, None).unwrap_err();
    assert!(error.to_string().contains("older than the released 0.9.0"));
}

#[test]
fn a_tag_without_a_release_is_only_finished_on_its_own_commit() {
    let mut fake = after_0_9_0();
    fake.tags
        .borrow_mut()
        .push(("v0.10.0".into(), COMMIT.into()));
    for log in [PORTUGUESE, ENGLISH] {
        fake.files.push((log, "v0.10.0", READY.into()));
    }
    let plan = |commit| plan(&fake, &logs(READY), "0.10.0", commit, None);
    assert_eq!(plan(COMMIT).unwrap(), Plan::Publish);
    assert!(plan("another").is_err());
}

#[test]
fn the_notes_hold_both_languages_and_the_installer() {
    let logs = Logs {
        portuguese: "## 1.2.3\n\n### Clipes\n\n- pt (#1)\n\n## 1.2.2\n- x\n".into(),
        english: "## 1.2.3\n\n### Clips\n\n- en (#1)\n\n## 1.2.2\n- x\n".into(),
    };
    let notes = notes(&logs, "1.2.3").unwrap();
    assert!(notes.starts_with("## Português\n\n### Clipes\n\n- pt (#1)\n\n### Instalar"));
    assert!(notes.contains("\n\n## English\n\n### Clips\n\n- en (#1)\n\n### Install or"));
    assert!(notes.contains("Get-FileHash .\\Bardo-Setup-1.2.3-x64.exe"));
    assert!(!notes.contains("1.2.2") && !notes.contains("- x"));
}

fn built(dir: &Path) -> Vec<Built> {
    let installer = dir.join("Bardo-Setup-0.10.0-x64.exe");
    fs::write(&installer, b"installer").unwrap();
    let line = format!(
        "{}  Bardo-Setup-0.10.0-x64.exe\n",
        sha256_file(&installer).unwrap()
    );
    fs::write(dir.join("Bardo-Setup-0.10.0-x64.exe.sha256"), line).unwrap();
    built_files(dir, "0.10.0").unwrap()
}

fn run(fake: &Fake, rehearsal: bool) -> anyhow::Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let order = Order {
        version: "0.10.0",
        commit: Some(COMMIT),
        notes: "notes",
        files: &built(dir.path()),
    };
    publish(fake, &order, rehearsal, |_| ())
}

fn assert_released(fake: &Fake) {
    let made = fake.of("v0.10.0");
    assert_eq!(made.len(), 1, "one release and no draft: {made:?}");
    assert!(!made[0].draft);
    assert_eq!(made[0].assets.len(), 2);
    assert!(made[0].assets.iter().all(|a| a.state == "uploaded"));
    assert_eq!(fake.tag_commit("v0.10.0").unwrap().as_deref(), Some(COMMIT));
}

#[test]
fn a_release_is_published_once() {
    let fake = after_0_9_0();
    run(&fake, false).unwrap();
    assert_released(&fake);
    let writes = fake.writes.get();
    run(&fake, false).unwrap();
    assert_eq!(fake.writes.get(), writes, "a repeated run changes nothing");
}

#[test]
fn errors_that_pass_leave_no_duplicate() {
    for works in [false, true] {
        for call in ["create", "delete", "upload", "publish"] {
            let fake = after_0_9_0().fail(call, works);
            // What an earlier run that failed left behind.
            fake.releases.borrow_mut().push(release(7, "v0.10.0", true));
            fake.next.set(7);
            run(&fake, false).unwrap_or_else(|e| panic!("{call} {works}: {e:#}"));
            assert_released(&fake);
        }
    }
}

#[test]
fn a_file_github_stored_differently_is_never_published() {
    let fake = after_0_9_0();
    fake.corrupt.set(true);
    assert!(run(&fake, false).is_err());
    assert!(fake.of("v0.10.0").iter().all(|r| r.draft));
    assert_eq!(fake.tag_commit("v0.10.0").unwrap(), None);
}

#[test]
fn a_refused_publish_leaves_no_tag_and_a_later_run_finishes() {
    let fake = after_0_9_0();
    fake.refuses.set(Some(404));
    assert!(run(&fake, false).is_err());
    assert_eq!(fake.tag_commit("v0.10.0").unwrap(), None);
    fake.refuses.set(None);
    run(&fake, false).unwrap();
    assert_released(&fake);
}

#[test]
fn a_late_re_run_never_puts_an_older_version_first() {
    let fake = after_0_9_0();
    let newer = release(8, "v0.11.0", false);
    fake.releases.borrow_mut().push(newer);
    let error = run(&fake, false).unwrap_err();
    assert!(error.to_string().contains("older than the released 0.11.0"));
    assert_eq!(fake.writes.get(), 0);
}

#[test]
fn a_draft_someone_else_made_is_left_alone() {
    let fake = after_0_9_0();
    let mut theirs = release(7, "v0.10.0", true);
    theirs.author.login = "someone".into();
    fake.releases.borrow_mut().push(theirs);
    assert!(run(&fake, false).is_err());
    assert_eq!(fake.writes.get(), 0);
}

#[test]
fn a_tag_on_another_commit_stops_the_release() {
    let fake = after_0_9_0();
    fake.tags
        .borrow_mut()
        .push(("v0.10.0".into(), "another".into()));
    assert!(run(&fake, false).is_err());
    assert_eq!(fake.writes.get(), 0);
}

#[test]
fn a_rehearsal_leaves_nothing() {
    let fake = after_0_9_0();
    run(&fake, true).unwrap();
    assert!(
        fake.writes.get() >= 4,
        "it made, filled and deleted a draft"
    );
    assert_eq!(fake.releases.borrow().len(), 1);
    assert_eq!(fake.tags.borrow().len(), 1);
}

#[test]
fn a_checksum_of_another_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    built(dir.path());
    fs::write(dir.path().join("Bardo-Setup-0.10.0-x64.exe"), b"other").unwrap();
    assert!(built_files(dir.path(), "0.10.0").is_err());
    assert!(built_files(dir.path(), "0.10.1").is_err());
}

#[test]
fn the_workspace_is_at_its_change_logs_newest_version() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let version = workspace_version(workspace).unwrap();
    let logs = Logs::read(workspace).unwrap();
    for (name, log) in logs.each() {
        assert_eq!(changelog::newest_version(log), Some(&*version), "{name}");
    }
    notes(&logs, &version).unwrap();
}

#[test]
fn github_s_answers_are_read() {
    let release: Release = serde_json::from_str(
        r#"{"id":488522839,"tag_name":"v0.9.0","draft":false,"prerelease":false,"name":"Bardo 0.9.0",
            "author":{"login":"github-actions[bot]","id":41898282},
            "assets":[{"id":1,"name":"a.exe","state":"uploaded","size":3,"digest":"sha256:ab"},
                      {"id":2,"name":"b","state":"starter","size":0,"digest":null}]}"#,
    )
    .unwrap();
    assert_eq!(release.assets[0].digest.as_deref(), Some("sha256:ab"));
    assert_eq!(release.assets[1].digest, None);
}
