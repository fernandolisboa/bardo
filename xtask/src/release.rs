//! Releases made by GitHub Actions (ADR-0069, `docs/releasing.md`).
//!
//! `cargo xtask release-plan`: what the Release workflow does with a
//! commit. Checks the change logs, writes the release notes from them, and
//! says whether the commit's version is to be published.
//!
//! `cargo xtask publish-release`: puts the built installer in a draft,
//! checks what GitHub stored, and publishes it. Publishing the draft is
//! what creates the tag, so the two appear together or not at all.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context as _, bail, ensure};

use crate::changelog;
use crate::ffmpeg::sha256_file;
use crate::github::{ApiError, Asset, GitHub, Release, Rest};
use crate::package::{installer_name, workspace_version};

/// The change logs, in the order the notes show them.
const PORTUGUESE: &str = "CHANGELOG.pt-BR.md";
const ENGLISH: &str = "CHANGELOG.md";

/// Who the workflow's token writes as.
const WORKFLOW: &str = "github-actions[bot]";

/// GitHub refuses longer notes.
const NOTES_LIMIT: usize = 125_000;

const ATTEMPTS: u32 = 5;

/// Waits between attempts; tests do not.
type Pause = fn(Duration);

/// A version as its numbers, for comparing.
fn numbers(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.split('.').map(|part| part.parse().ok());
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}

fn tag_of(version: &str) -> String {
    format!("v{version}")
}

/// The change logs of one commit.
struct Logs {
    portuguese: String,
    english: String,
}

impl Logs {
    fn read(workspace: &Path) -> anyhow::Result<Self> {
        let read = |name: &str| {
            fs::read_to_string(workspace.join(name))
                .map(|text| text.replace("\r\n", "\n"))
                .with_context(|| format!("reading {name}"))
        };
        Ok(Self {
            portuguese: read(PORTUGUESE)?,
            english: read(ENGLISH)?,
        })
    }

    fn each(&self) -> [(&'static str, &str); 2] {
        [(PORTUGUESE, &self.portuguese), (ENGLISH, &self.english)]
    }

    /// Whether either log holds entries no version has yet.
    fn has_unreleased_entries(&self) -> bool {
        self.each()
            .iter()
            .any(|(_, log)| changelog::body(log, changelog::UNRELEASED).is_some())
    }
}

/// The notes of `version`: its section in each language, with how to
/// install it.
fn notes(logs: &Logs, version: &str) -> anyhow::Result<String> {
    let section = |name: &str, log: &str| {
        changelog::body(log, version)
            .with_context(|| format!("{name} has no entries under `## {version}`"))
    };
    let portuguese = section(PORTUGUESE, &logs.portuguese)?;
    let english = section(ENGLISH, &logs.english)?;
    let installer = installer_name(version);
    let notes = format!(
        "## Português\n\n{portuguese}\n\n\
         ### Instalar ou atualizar\n\n\
         O Bardo já instalado oferece esta versão em Configurações › Sobre › Atualizações. \
         Para instalar à mão, baixe `{installer}` e execute; o instalador não é assinado, \
         então o SmartScreen do Windows mostra \"O Windows protegeu o computador\": escolha \
         **Mais informações** e depois **Executar assim mesmo**. `{installer}.sha256` traz o \
         SHA-256 dele (`Get-FileHash .\\{installer}`).\n\n\
         **Guia.** https://fernandolisboa.github.io/bardo/\n\n\
         ## English\n\n{english}\n\n\
         ### Install or update\n\n\
         An installed Bardo offers this version in Settings › About › Updates. To install by \
         hand, download `{installer}` and run it; the installer is not signed, so Windows \
         SmartScreen shows \"Windows protected your PC\": choose **More info**, then **Run \
         anyway**. `{installer}.sha256` holds its SHA-256 (`Get-FileHash .\\{installer}`).\n\n\
         **Guide.** https://fernandolisboa.github.io/bardo/\n"
    );
    let length = notes.chars().count();
    ensure!(
        length <= NOTES_LIMIT,
        "the notes of {version} have {length} characters; GitHub takes {NOTES_LIMIT}"
    );
    Ok(notes)
}

#[derive(Debug, PartialEq, Eq)]
enum Plan {
    /// The version is new: publish it from this commit.
    Publish,
    /// Nothing to publish, and why.
    Leave(String),
}

/// What to do with `commit`, whose workspace is at `version`. `base` is
/// the commit a pull request would merge into.
fn plan(
    github: &dyn GitHub,
    logs: &Logs,
    version: &str,
    commit: &str,
    base: Option<&str>,
) -> anyhow::Result<Plan> {
    for (name, log) in logs.each() {
        let newest = changelog::newest_version(log);
        ensure!(
            newest == Some(version),
            "{name}: its newest version is {}, and Cargo.toml says {version}",
            newest.unwrap_or("missing")
        );
    }

    let tag = tag_of(version);
    let releases = github.releases()?;
    let published = releases.iter().any(|r| !r.draft && r.tag_name == tag);
    let tagged = github.tag_commit(&tag)?;

    // The newest section that is out, which is the one before `version`
    // when `version` is about to be released.
    let is_out = |version: &&str| {
        let tag = tag_of(version);
        releases.iter().any(|r| !r.draft && r.tag_name == tag)
    };
    if let Some(out) = changelog::versions(&logs.english).find(is_out) {
        check_released_section(github, logs, out)?;
    }

    if let Some(tagged) = &tagged {
        if published {
            return Ok(Plan::Leave(format!("{version} is already released")));
        }
        // Never this workflow's doing, unless GitHub failed halfway
        // through publishing this very commit.
        ensure!(
            tagged == commit,
            "{tag} exists, on {tagged}, but no release is published for it: \
             publish or delete it by hand"
        );
    }
    ensure!(
        !published || tagged.is_some(),
        "a release is published for {tag}, but the tag is gone"
    );

    ensure_newest(&releases, version)?;

    if logs.has_unreleased_entries() {
        let why = format!(
            "{version} is not released, and the change logs hold entries under \
             `## {}`: move them under `## {version}`",
            changelog::UNRELEASED
        );
        // The pull request that raises the version must not merge like
        // that; one that merges while a release is being made may.
        if let Some(base) = base {
            let manifest = github.file("Cargo.toml", base)?;
            ensure!(crate::package::version_in(&manifest)? == version, why);
        }
        return Ok(Plan::Leave(why));
    }
    Ok(Plan::Publish)
}

/// Fails unless `version` is above every released one: publishing makes it
/// the latest, which is what installed copies update to.
fn ensure_newest(releases: &[Release], version: &str) -> anyhow::Result<()> {
    let wanted = numbers(version)
        .with_context(|| format!("the workspace version {version} is not three numbers"))?;
    let newer = releases
        .iter()
        .filter(|r| !r.draft && !r.prerelease)
        .filter_map(|r| r.tag_name.strip_prefix('v'))
        .find(|released| numbers(released).is_some_and(|n| n > wanted));
    if let Some(newer) = newer {
        bail!("{version} is older than the released {newer}");
    }
    Ok(())
}

/// A released version's section is closed: an entry written there after
/// its tag would be missing from its notes and from the next version's.
fn check_released_section(github: &dyn GitHub, logs: &Logs, version: &str) -> anyhow::Result<()> {
    let tag = tag_of(version);
    for (name, log) in logs.each() {
        let released = github.file(name, &tag)?;
        let issues = |log: &str| -> BTreeSet<u32> {
            changelog::body(log, version)
                .map(|body| changelog::issue_numbers(&body).into_iter().collect())
                .unwrap_or_default()
        };
        let late: Vec<String> = issues(log)
            .difference(&issues(&released))
            .map(|issue| format!("#{issue}"))
            .collect();
        ensure!(
            late.is_empty(),
            "{name}: {} under `## {version}`, which is already released: \
             move to `## {}`",
            late.join(", "),
            changelog::UNRELEASED
        );
    }
    Ok(())
}

/// `cargo xtask release-plan --commit <sha> [--base <sha>] --notes <path>`.
pub fn run_plan(workspace: &Path, args: &[String]) -> anyhow::Result<()> {
    let args = Args::parse(args, &["--commit", "--base", "--notes"], &[])?;
    let version = workspace_version(workspace)?;
    let logs = Logs::read(workspace)?;
    let plan = plan(
        &Rest::from_env()?,
        &logs,
        &version,
        args.need("--commit")?,
        args.get("--base"),
    )?;
    fs::write(args.need("--notes")?, notes(&logs, &version)?)?;
    let publish = match &plan {
        Plan::Publish => {
            println!("::notice::{version} is new: this commit can release it");
            true
        }
        // The usual merge says nothing; an unreleased version is worth
        // seeing on the run's page.
        Plan::Leave(why) if why.ends_with("already released") => {
            println!("release-plan: {why}");
            false
        }
        Plan::Leave(why) => {
            println!("::warning::{why}");
            false
        }
    };
    if let Some(output) = std::env::var_os("GITHUB_OUTPUT") {
        use std::io::Write as _;
        let mut output = fs::OpenOptions::new().append(true).open(output)?;
        writeln!(output, "version={version}\npublish={publish}")?;
    }
    Ok(())
}

/// A file of the release, as built.
struct Built {
    name: String,
    path: PathBuf,
    size: u64,
    sha256: String,
}

/// The installer and its `.sha256` file in `dir`, which must agree: the
/// two files, and the names, the app's update looks for (ADR-0011).
fn built_files(dir: &Path, version: &str) -> anyhow::Result<Vec<Built>> {
    let installer = installer_name(version);
    let files = [installer.clone(), format!("{installer}.sha256")]
        .into_iter()
        .map(|name| {
            let path = dir.join(&name);
            Ok(Built {
                size: fs::metadata(&path)
                    .with_context(|| format!("{} was not built", path.display()))?
                    .len(),
                sha256: sha256_file(&path)?,
                name,
                path,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    let line = fs::read_to_string(&files[1].path)?;
    let mut words = line.split_whitespace();
    ensure!(
        words.next() == Some(files[0].sha256.as_str())
            && words.next().map(|name| name.trim_start_matches('*')) == Some(installer.as_str()),
        "{} does not hold the SHA-256 of {installer}",
        files[1].name
    );
    Ok(files)
}

/// One release to make.
struct Order<'a> {
    version: &'a str,
    /// Where the tag goes; a rehearsal outside main has none.
    commit: Option<&'a str>,
    notes: &'a str,
    files: &'a [Built],
}

/// Publishes `order`, or, for a rehearsal, does all of it up to the draft
/// and deletes the draft. Safe to run again after any failure.
fn publish(
    github: &dyn GitHub,
    order: &Order,
    rehearsal: bool,
    pause: Pause,
) -> anyhow::Result<()> {
    let version = order.version;
    let release_tag = tag_of(version);
    let tag = if rehearsal {
        format!("rehearsal-{release_tag}")
    } else {
        // The plan was made before the build: look again.
        let commit = order.commit.context("a release needs its commit")?;
        if let Some(tagged) = github.tag_commit(&release_tag)? {
            ensure!(tagged == commit, "{release_tag} is already on {tagged}");
        }
        let releases = github.releases()?;
        if let Some(done) = releases
            .iter()
            .find(|r| !r.draft && r.tag_name == release_tag)
        {
            check_assets(done, order.files)?;
            println!("publish-release: {version} is already published");
            return Ok(());
        }
        // A re-run of this job can come after a later version is out.
        ensure_newest(&releases, version)?;
        release_tag
    };

    let draft = make_draft(github, order, &tag, pause)?;
    println!("publish-release: draft {} made", draft.id);
    for file in order.files {
        upload(github, draft.id, file, pause)?;
        println!(
            "publish-release: {} uploaded, {} bytes, SHA-256 {}",
            file.name, file.size, file.sha256
        );
    }
    check_assets(&github.release(draft.id)?, order.files)?;
    println!("publish-release: GitHub holds the files as built");

    if rehearsal {
        clear_drafts(github, &tag, None, pause)?;
        println!("publish-release: rehearsal over, draft deleted, nothing published");
        return Ok(());
    }

    // A draft whose creation answered an error can show up late.
    clear_drafts(github, &tag, Some(draft.id), pause)?;
    let commit = order.commit.context("a release needs its commit")?;
    retried(
        pause,
        || github.publish(draft.id, &tag, commit),
        || Ok(!github.release(draft.id)?.draft),
    )
    .with_context(|| {
        format!(
            "publishing {tag} (a 403 or 404 here means the workflow files on main are \
             no longer this commit's: see docs/releasing.md)"
        )
    })?;

    let mut problem = String::new();
    for attempt in 1..=ATTEMPTS {
        let tagged = github.tag_commit(&tag)?;
        let latest = github.latest_tag()?;
        if tagged.as_deref() == Some(commit) && latest.as_deref() == Some(&tag) {
            println!("::notice::Bardo {version} is published as the latest release");
            return Ok(());
        }
        problem = format!("{tag} is on {tagged:?}, and the latest release is {latest:?}");
        pause(Duration::from_secs(u64::from(attempt) * 5));
    }
    bail!("{version} was published, but {problem}")
}

/// A new, empty draft for `tag`, and the only one. GitHub can answer an
/// error and still have made the draft, so what a failed attempt left is
/// deleted before the next.
fn make_draft(
    github: &dyn GitHub,
    order: &Order,
    tag: &str,
    pause: Pause,
) -> anyhow::Result<Release> {
    let mut attempt = 1;
    loop {
        clear_drafts(github, tag, None, pause)?;
        let title = format!("Bardo {}", order.version);
        match github.create_draft(tag, order.commit, &title, order.notes) {
            Ok(draft) => return Ok(draft),
            Err(error) if attempt < ATTEMPTS && error.is_passing() => {
                println!("::warning::creating the draft: {error}");
                pause(Duration::from_secs(u64::from(attempt) * 10));
                attempt += 1;
            }
            Err(error) => {
                return Err(error).with_context(|| format!("creating the draft of {tag}"));
            }
        }
    }
}

/// Deletes the drafts of `tag` this workflow made, except `keep`.
fn clear_drafts(
    github: &dyn GitHub,
    tag: &str,
    keep: Option<u64>,
    pause: Pause,
) -> anyhow::Result<()> {
    for draft in github.releases()? {
        if !draft.draft || draft.tag_name != tag || Some(draft.id) == keep {
            continue;
        }
        ensure!(
            draft.author.login == WORKFLOW,
            "{} has a draft for {tag}: publish or delete it first",
            draft.author.login
        );
        println!("publish-release: deleting draft {}", draft.id);
        retried(
            pause,
            || match github.delete_release(draft.id) {
                Err(ApiError::Status(404, _)) => Ok(()),
                other => other,
            },
            || Ok(false),
        )
        .with_context(|| format!("deleting draft {}", draft.id))?;
    }
    Ok(())
}

fn upload(github: &dyn GitHub, release: u64, file: &Built, pause: Pause) -> anyhow::Result<()> {
    retried(
        pause,
        || github.upload(release, &file.name, &file.path),
        || {
            // A cut upload leaves a broken file that holds the name.
            for asset in github.release(release)?.assets {
                if asset.name == file.name {
                    if matches(&asset, file) {
                        return Ok(true);
                    }
                    github.delete_asset(asset.id)?;
                }
            }
            Ok(false)
        },
    )
    .with_context(|| format!("uploading {}", file.name))
}

/// Runs `call` until it works. After an error that may pass, `done` says
/// whether it worked anyway, and clears up before the next attempt.
fn retried(
    pause: Pause,
    call: impl Fn() -> Result<(), ApiError>,
    done: impl Fn() -> Result<bool, ApiError>,
) -> anyhow::Result<()> {
    let mut attempt = 1;
    loop {
        let Err(error) = call() else {
            return Ok(());
        };
        if !error.is_passing() {
            return Err(error.into());
        }
        println!("::warning::attempt {attempt}: {error}");
        pause(Duration::from_secs(u64::from(attempt) * 10));
        match done() {
            Ok(true) => return Ok(()),
            Ok(false) if attempt < ATTEMPTS => {}
            Err(second) if attempt < ATTEMPTS && second.is_passing() => {}
            Err(second) => return Err(second.into()),
            Ok(false) => return Err(error.into()),
        }
        attempt += 1;
    }
}

fn matches(asset: &Asset, file: &Built) -> bool {
    asset.name == file.name
        && asset.state == "uploaded"
        && asset.size == file.size
        && asset.digest.as_deref() == Some(&format!("sha256:{}", file.sha256))
}

/// The release holds `files`, whole, and nothing else.
fn check_assets(release: &Release, files: &[Built]) -> anyhow::Result<()> {
    ensure!(
        release.assets.len() == files.len()
            && files
                .iter()
                .all(|file| release.assets.iter().any(|asset| matches(asset, file))),
        "release {} does not hold the files as built: {:?}",
        release.id,
        release.assets
    );
    Ok(())
}

/// `cargo xtask publish-release --version <x.y.z> --dir <dir> --notes
/// <path> [--commit <sha>] [--rehearsal]`.
pub fn run_publish(args: &[String]) -> anyhow::Result<()> {
    let args = Args::parse(
        args,
        &["--version", "--dir", "--notes", "--commit"],
        &["--rehearsal"],
    )?;
    let version = args.need("--version")?;
    let files = built_files(Path::new(args.need("--dir")?), version)?;
    let notes = fs::read_to_string(args.need("--notes")?)?;
    ensure!(!notes.trim().is_empty(), "the notes are empty");
    publish(
        &Rest::from_env()?,
        &Order {
            version,
            commit: args.get("--commit"),
            notes: &notes,
            files: &files,
        },
        args.has("--rehearsal"),
        std::thread::sleep,
    )
}

/// `--name value` options and `--name` switches.
struct Args(Vec<(String, String)>);

impl Args {
    fn parse(args: &[String], options: &[&str], switches: &[&str]) -> anyhow::Result<Self> {
        let mut read = Vec::new();
        let mut args = args.iter();
        while let Some(name) = args.next() {
            let value = if options.contains(&name.as_str()) {
                args.next()
                    .with_context(|| format!("{name} needs a value"))?
                    .clone()
            } else if switches.contains(&name.as_str()) {
                String::new()
            } else {
                bail!("unknown option {name}");
            };
            read.push((name.clone(), value));
        }
        Ok(Self(read))
    }

    /// An option left empty counts as not given.
    fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(n, value)| n == name && !value.is_empty())
            .map(|(_, value)| value.as_str())
    }

    fn need(&self, name: &str) -> anyhow::Result<&str> {
        self.get(name).with_context(|| format!("{name} is missing"))
    }

    fn has(&self, name: &str) -> bool {
        self.0.iter().any(|(n, _)| n == name)
    }
}

#[cfg(test)]
#[path = "release_tests.rs"]
mod tests;
