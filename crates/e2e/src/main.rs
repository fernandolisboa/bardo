//! `bardo-e2e`: drives Bardo through its app state for the Windows
//! end-to-end jobs (issue #166), the way the window does, against the real
//! platform: the user's folders, Credential Manager and Task Scheduler.
//!
//! It runs from a folder holding a `bardo.exe`: beside the installed one it
//! is the installed copy (its folders, its ffmpeg); beside a copy outside
//! the installed layout it is a copy built from source (`Bardo Dev`). The
//! agent's task it sets up runs that `bardo.exe`, as the window's would.
//!
//! Each command does one thing a person does in Bardo and prints what Bardo
//! shows as JSON; the job's script checks the rest from outside.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context as _, anyhow, bail};
use bardo_app::{
    AgentStatus, Bardo, ItemEffect, KeyState, Providers, Repositories, SettingsPassword,
};
use bardo_domain::{
    AgentTask, AgentTaskError, ChannelDraft, ContentLanguage, Country, JobId, Network,
    NetworkAccountDraft, Provider,
};
use bardo_e2e::{JOB_PATIENCE, capture_seed, files, measure, seed, wait_for};
use bardo_storage::{DataPaths, Database};
use serde_json::{Value, json};

mod accounts;
mod beside;
#[cfg(feature = "qa-capture")]
mod capture;
mod cassettes;
#[cfg(test)]
mod catalog;
mod connected;
mod journeys;
mod look_at;
mod machine;
mod manual;
mod media;
mod motion_guide;
mod plants;
mod review;
mod seed_texts;
mod sent;
mod sheets;
mod shots;
mod stage;
/// The stand-in `claude` of the plan-run tests.
#[path = "../../ai/standin/main.rs"]
#[allow(dead_code)]
mod standin;
mod states;

const USAGE: &str = "usage: bardo-e2e <state | save-keys [app | but <provider>...] | remove-keys [<provider>...] \
                     | save-app-credentials | seed-channel \
                     | export-settings <file> <password> | import-settings <file> <password> \
                     | diagnostics <zip> | agent <on|off|start> | backup <zip> [media] \
                     | restore <zip> [now] | window-lock | seed-showcase | seed-texts | seed-recording | seed-world | block-world \
                     | seed-capture | capture-scenes <title> | expire-staged | large-picture <file> \
                     | recording-away <title> [back] | long-recording <from> <file> | stage <name> \
                     | check-shots <folder> | sheets <folder> <out> | proxies | edit-cut | cut-state \
                     | render <networks|all> [cancel-second] | wait-jobs \
                     | media-fixtures <folder> | import-media <file>... | export <networks|all> [title] \
                     | motion-guide-cpp | manual \
                     | cassettes <list | pack <out> <id>[:plays]... | check <folder>> \
                     | capture <plan | prices | rehearse | run | gate | merge> \
                     | connect <all | network...> \
                     | journeys <plan <out.json> <pass> [--bardo <mark> [--after <rounds>]] <folder>... | report <folder>> \
                     | seed-library | start-over | seed-release <version> [sql]... | set <sql> \
                     | machine <forget-key | keys | rows | job-times | look-in | search | edge-debugging | recycle-bin | recycled | bin-list | bin-restore | bin-empty | sign-in | claude-launcher | drive | move | remove | copy | write> ... \
                     | review <deal <run> <out> | again <out> | tally <out> | score <out>> \
                     | clock <+3d2h|time> | consent <allow|deny> \
                     | timezone <zone> | hold-port <port> | free-port <port> | delete-files <pattern> \
                     | rename-files <pattern> <suffix> | copy-file <pattern> <to> | grow-files <pattern> <megabytes> | hold-files <pattern> \
                     | long-copy <pattern> <times> | slow-start <pattern> | slow-speech <pattern> \
                     | look <theme> <style> <language> <size> | put <state>... | set-aside \
                     | query <sql> | change <sql> | write <sql> | held | source-file <name> \
                     | add-source <name> <channel> <link> <author> \
                     | file <list | aside | back | remove | copy | move | spoil | grow> … | disk <fill | free> … \
                     | windows-mode <light | dark> | wait <seconds> | measure <files> <folder> [<from>-<to>] | measure voices <files> <folder>>";

/// The channel and account names `seed-channel` makes, which a diagnostic
/// export must never show.
const CHANNEL_NAME: &str = "Canal Único de Teste";
const ACCOUNT_HANDLE: &str = "bardo_e2e_handle";

fn main() -> anyhow::Result<()> {
    bardo_storage::use_data_home(bardo_app::this_data_home());
    bardo_app::start_qa();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first() else {
        bail!("{USAGE}");
    };
    if command == "window-lock" {
        return window_lock();
    }
    // Reads screenshots only: no Bardo opens.
    if let ("check-shots", [folder]) = (command.as_str(), &args[1..]) {
        let out = shots::check_shots(Path::new(folder))?;
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }
    if let ("sheets", [folder, out]) = (command.as_str(), &args[1..]) {
        let out = sheets::sheets(Path::new(folder), Path::new(out))?;
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }
    // Prints the manual regression from the repository: no Bardo opens.
    if let ("manual", []) = (command.as_str(), &args[1..]) {
        print!("{}", manual::Manual::read(Path::new("."))?.markdown());
        return Ok(());
    }
    // The recorded answers of a QA run: no Bardo opens.
    if command == "cassettes" {
        return cassettes::run(&args[1..]);
    }
    // The capture run, or its rehearsal: on a Bardo of its own.
    #[cfg(feature = "qa-capture")]
    if command == "capture" {
        return capture::run(&args[1..]);
    }
    // The QA runner's plan and its report: no Bardo opens.
    if command == "journeys" {
        return journeys::run(&args[1..]);
    }
    // What the blind reviewers get and said: no Bardo opens.
    if command == "review" {
        return review::run(&args[1..]);
    }
    // What happens around an open Bardo in a journey.
    if let Some(out) = beside::run(&args) {
        println!("{}", serde_json::to_string_pretty(&out?)?);
        return Ok(());
    }
    // Reads or writes the database beside an open Bardo.
    let read = match (command.as_str(), &args[1..]) {
        ("query", [sql]) => Some(look_at::query(
            &bardo_storage::default_database_path()?,
            sql,
        )?),
        ("change" | "write", [sql]) => Some(look_at::write(
            &bardo_storage::default_database_path()?,
            sql,
        )?),
        ("held", []) => Some(look_at::held(&bardo_storage::default_database_path()?)?),
        _ => None,
    };
    if let Some(out) = read {
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }
    // Makes a file to choose in Bardo: no Bardo opens.
    if let ("source-file", [name]) = (command.as_str(), &args[1..]) {
        let file = stage::source_file(name)?;
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({ "file": file }))?
        );
        return Ok(());
    }
    // Writes the database of a closed Bardo: no Bardo opens.
    if let ("put", names) = (command.as_str(), &args[1..])
        && !names.is_empty()
    {
        let out = states::put(
            &bardo_storage::default_database_path()?,
            &projects_folder()?,
            Path::new("."),
            names,
        )?;
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }
    // Leaves a closed Bardo as one never opened: no Bardo opens.
    if let ("set-aside", []) = (command.as_str(), &args[1..]) {
        let out = states::set_aside(
            &bardo_storage::default_database_path()?,
            &projects_folder()?,
        )?;
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }
    // Answers as Claude Code does, for the `claude.cmd` of a run.
    if let ("stand-in", [folder, asked @ ..]) = (command.as_str(), &args[1..]) {
        standin::play(Path::new(folder), asked);
        return Ok(());
    }
    // Changes the computer around a QA run's Bardo: none opens.
    let changed = match (command.as_str(), &args[1..]) {
        ("start-over", []) => Some(machine::start_over()?),
        ("seed-release", [release, changes @ ..]) => Some(machine::seed_release(release, changes)?),
        ("set", [sql]) => Some(machine::set(sql)?),
        ("machine", what) => Some(machine::machine(what)?),
        _ => None,
    };
    if let Some(out) = changed {
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }
    // What happens to files beside Bardo, open or not.
    let beside = match (command.as_str(), &args[1..]) {
        ("file", words) => Some(files::file(words)?),
        ("disk", words) => Some(files::disk(words)?),
        ("sent", [cassette, file]) => Some(files::sent(cassette, file)?),
        ("windows-mode", [mode]) => Some(files::windows_mode(mode)?),
        ("wait", [seconds]) => {
            let seconds: f32 = seconds.parse().context("wait takes seconds")?;
            anyhow::ensure!(
                (0.0..=120.0).contains(&seconds),
                "wait takes 0 to 120 seconds"
            );
            std::thread::sleep(std::time::Duration::from_secs_f32(seconds));
            Some(serde_json::json!({ "waited": seconds }))
        }
        ("measure", [what, pattern, folder]) if what == "voices" => {
            Some(measure::voices(pattern, Path::new(folder))?)
        }
        ("measure", [pattern, folder]) => Some(measure::measure(pattern, Path::new(folder), None)?),
        ("measure", [pattern, folder, stretch]) => {
            Some(measure::measure(pattern, Path::new(folder), Some(stretch))?)
        }
        _ => None,
    };
    if let Some(out) = beside {
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }
    // Runs the installed C++ motion-guide engine only: no Bardo opens.
    if let ("motion-guide-cpp", []) = (command.as_str(), &args[1..]) {
        let out = motion_guide::motion_guide_cpp()?;
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }
    let mut bardo = start()?;
    let out = match (command.as_str(), &args[1..]) {
        ("state", []) => state(&bardo)?,
        ("stay-open", [seconds]) => {
            std::thread::sleep(Duration::from_secs(seconds.parse()?));
            json!({ "open_for": seconds })
        }
        ("save-keys", []) => save_keys(&mut bardo, true, &[])?,
        ("save-keys", [only]) if only == "app" => save_keys(&mut bardo, false, &[])?,
        ("save-keys", [but, left_out @ ..]) if but == "but" && !left_out.is_empty() => {
            save_keys(&mut bardo, true, left_out)?
        }
        ("remove-keys", []) => remove_every_key(&mut bardo)?,
        ("save-app-credentials", []) => save_app_credentials(&mut bardo)?,
        ("connect", networks) if !networks.is_empty() => {
            connected::connect(&mut bardo, &networks.join(","))?
        }
        ("remove-keys", providers) if !providers.is_empty() => remove_keys(&mut bardo, providers)?,
        ("seed-channel", []) => seed_channel(&bardo)?,
        ("export-settings", [file, password]) => export_settings(&bardo, file, password)?,
        ("import-settings", [file, password]) => import_settings(&mut bardo, file, password)?,
        ("diagnostics", [zip]) => diagnostics(&bardo, zip)?,
        ("agent", [step]) => agent(&mut bardo, step)?,
        ("backup", [zip]) => backup(&bardo, zip, false)?,
        ("backup", [zip, media]) if media == "media" => backup(&bardo, zip, true)?,
        ("restore", [zip]) => restore(&bardo, zip)?,
        // In place at once, as the next start of Bardo would put it: for a
        // journey that starts from the data of an older Bardo.
        ("restore", [zip, now]) if now == "now" => {
            let staged = restore(&bardo, zip)?;
            drop(bardo);
            let paths = DataPaths::local_default()?;
            let outcome = bardo_storage::apply_pending_restore(&paths)
                .with_context(|| format!("no restore was staged: {staged}"))?;
            anyhow::ensure!(outcome.succeeded(), "the backup did not go in place");
            println!("{}", serde_json::to_string_pretty(&staged)?);
            return Ok(());
        }
        ("seed-showcase", []) => seed::seed_showcase(&mut bardo, &DataPaths::local_default()?)?,
        ("seed-library", []) => {
            machine::in_a_run()?;
            seed::seed_library(&mut bardo, &DataPaths::local_default()?)?
        }
        ("seed-texts", []) => {
            machine::in_a_run()?;
            seed_texts::seed_texts(&bardo, &DataPaths::local_default()?)?
        }
        ("seed-recording", []) => {
            machine::in_a_run()?;
            seed_texts::seed_recording(&bardo, &DataPaths::local_default()?)?
        }
        ("seed-world", []) => {
            machine::in_a_run()?;
            seed_texts::seed_world(&bardo)?
        }
        ("block-world", []) => {
            machine::in_a_run()?;
            seed_texts::block_world(&bardo)?
        }
        ("stage", [name]) => seed::stage::stage(&mut bardo, &DataPaths::local_default()?, name)?,
        ("seed-capture", []) => capture_seed::seed_capture(&bardo, &DataPaths::local_default()?)?,
        ("capture-scenes", [title]) => {
            capture_seed::capture_scenes(&bardo, &DataPaths::local_default()?, title)?
        }
        ("large-picture", [file]) => capture_seed::large_picture(Path::new(file))?,
        ("recording-away", [title, back @ ..]) if back.is_empty() || back == ["back"] => {
            let paths = DataPaths::local_default()?;
            capture_seed::recording_away(&bardo, &paths, title, !back.is_empty())?
        }
        ("long-recording", [from, out]) => {
            capture_seed::long_recording(Path::new(from), Path::new(out))?
        }
        ("expire-staged", []) => capture_seed::expire_staged(&DataPaths::local_default()?)?,
        ("look", [theme, style, language, size]) => {
            look_at::look(&mut bardo, [theme, style, language, size])?
        }
        ("add-source", [name, channel, link, author]) => {
            stage::add_source(&mut bardo, name, [channel, link, author])?
        }
        ("proxies", []) => media::proxies(&bardo)?,
        ("edit-cut", []) => media::edit_cut(&bardo)?,
        ("cut-state", []) => media::cut_state(&bardo)?,
        ("render", [list]) => media::render(&bardo, list, false)?,
        ("render", [list, cancel]) if cancel == "cancel-second" => {
            media::render(&bardo, list, true)?
        }
        ("wait-jobs", []) => media::wait_jobs(&bardo)?,
        ("media-fixtures", [folder]) => media::media_fixtures(Path::new(folder))?,
        ("import-media", files) if !files.is_empty() => media::import_media(&bardo, files)?,
        ("export", [list]) => media::export(&bardo, list, None)?,
        ("export", [list, title]) => media::export(&bardo, list, Some(title))?,
        _ => bail!("{USAGE}"),
    };
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}

/// Where the folders of the projects are.
fn projects_folder() -> anyhow::Result<PathBuf> {
    let home = bardo_storage::data_home();
    let places = bardo_storage::folder_places(home, bardo_storage::default_projects_dir()?);
    let projects = places.documents.map(|folder| folder.join(home.folder()));
    Ok(projects.unwrap_or(places.old_media))
}

/// Opens Bardo as the window does, logging where it logs.
fn start() -> anyhow::Result<Bardo> {
    let paths = DataPaths::local_default()?;
    let db_path = bardo_storage::default_database_path()?;
    let db = Database::open(&db_path)
        .with_context(|| format!("opening the database at {}", db_path.display()))?;
    let exports = bardo_storage::LocalExportFiles::new(bardo_storage::default_exports_dir());
    let voice_samples =
        bardo_storage::LocalVoiceSamples::new(bardo_storage::default_voice_samples_dir()?);
    let mut repositories = Repositories::local(
        db,
        bardo_storage::platform_secret_store()?,
        bardo_storage::platform_connection_secrets()?,
        bardo_storage::platform_bank_keys()?,
        Box::new(exports),
        Box::new(voice_samples),
        paths,
    );
    repositories.agent_task = Arc::new(BesideBardo(repositories.agent_task.clone()));
    let bardo = Bardo::start(repositories, Providers::live(), Some("en-US"))?;
    if let Some(log) = bardo_app::logging::default_log_path() {
        let _ = bardo_app::logging::init(&log, bardo.redactor());
    }
    Ok(bardo)
}

/// The agent's task, set up to run the `bardo.exe` beside this program,
/// as Bardo's window sets it up to run itself.
struct BesideBardo(Arc<dyn AgentTask>);

impl AgentTask for BesideBardo {
    fn is_registered(&self) -> Result<bool, AgentTaskError> {
        self.0.is_registered()
    }

    fn register(&self, program: &Path) -> Result<(), AgentTaskError> {
        self.0.register(&bardo_beside(program))
    }

    fn start(&self) -> Result<(), AgentTaskError> {
        self.0.start()
    }

    fn remove(&self) -> Result<(), AgentTaskError> {
        self.0.remove()
    }
}

fn bardo_beside(program: &Path) -> PathBuf {
    program.with_file_name(if cfg!(windows) { "bardo.exe" } else { "bardo" })
}

/// What the screens would show, for the script to read.
fn state(bardo: &Bardo) -> anyhow::Result<Value> {
    let keys: serde_json::Map<String, Value> = bardo
        .provider_keys()
        .into_iter()
        .map(|status| (status.provider.code().to_owned(), key_state(&status.state)))
        .collect();
    let credentials: serde_json::Map<String, Value> = bardo
        .app_credentials()
        .into_iter()
        .map(|status| (status.network.code().to_owned(), key_state(&status.state)))
        .collect();
    let backups = bardo.backup_view();
    let updates = bardo.update_view();
    Ok(json!({
        "profile": bardo.profile().id.to_string(),
        "data_home": bardo_storage::data_home().folder(),
        "privacy_accepted": bardo.privacy_accepted(),
        "agent": agent_status(bardo.background_agent()),
        "keys": keys,
        "app_credentials": credentials,
        "channels": bardo.channels()?.iter().map(|c| c.details.name().to_owned()).collect::<Vec<_>>(),
        // Offered with no file on a copy's first start; with the installer's
        // file after a first install.
        "settings_offer": bardo.settings_offer().map(|offer| json!({ "file": offer.file })),
        "restart_needed": backups.restart_needed,
        "restore_block": backups.restore_block.map(|block| format!("{block:?}")),
        "last_restore": backups.last_restore.map(|outcome| json!({
            "succeeded": outcome.succeeded(),
            "failure": outcome.failure,
        })),
        "set_up_again": backups.set_up_again.iter().map(|item| format!("{item:?}")).collect::<Vec<_>>(),
        "installation": format!("{:?}", updates.installation),
        "update_check_on": updates.check_on,
        "update_banner": updates.banner,
    }))
}

fn key_state(state: &KeyState) -> Value {
    match state {
        KeyState::Saved { hint } => json!({ "saved": true, "hint": hint }),
        other => json!({ "saved": false, "state": format!("{other:?}") }),
    }
}

fn agent_status(status: AgentStatus) -> &'static str {
    match status {
        AgentStatus::Off => "off",
        AgentStatus::Running => "running",
        AgentStatus::NotRunning => "not-running",
    }
}

/// A made-up key in each provider's shape, distinct per profile so a
/// search for it finds only this run's.
fn fixture_key(provider: Provider, profile: &str) -> String {
    let tail: String = profile
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(12)
        .collect();
    match provider {
        Provider::Higgsfield => format!("e2e-key-id-{tail}:e2e-key-secret-{tail}"),
        // The five fields saved as one (ADR-0025).
        Provider::BytePlus => {
            format!("e2e-byteplus-key-{tail}|e2e-ak-{tail}|e2e-sk-{tail}|e2e-bucket|ap-southeast-1")
        }
        other => format!("e2e-{}-key-{tail}", other.code()),
    }
}

/// Takes away every key `save-keys` put there, as one by one in Settings.
fn remove_every_key(bardo: &mut Bardo) -> anyhow::Result<Value> {
    for provider in Provider::with_keys() {
        bardo
            .remove_provider_key(provider)
            .map_err(|error| anyhow!("removing the {} key: {error:?}", provider.code()))?;
    }
    for project in bardo.projects()? {
        for status in bardo.project_keys(project.id) {
            if matches!(status.key.state, KeyState::Saved { .. }) {
                bardo
                    .remove_project_key(project.id, status.key.provider)
                    .map_err(|error| anyhow!("the project's key: {error:?}"))?;
            }
        }
    }
    Ok(json!({ "keys": 0 }))
}

/// Saves a key for every provider that takes one, after accepting the
/// privacy policy YouTube's key waits for. Those of `left_out`, by their
/// codes, stay without one. Prints the keys. Without `projects` a key a
/// project notes as its own stays one that cannot be read.
fn save_keys(bardo: &mut Bardo, projects: bool, left_out: &[String]) -> anyhow::Result<Value> {
    if let Some(unknown) = left_out
        .iter()
        .find(|code| !Provider::with_keys().any(|provider| provider.code() == code.as_str()))
    {
        bail!("no provider with a key is called {unknown}");
    }
    let has_one = |provider: Provider| !left_out.iter().any(|code| code == provider.code());
    bardo.accept_privacy_policy()?;
    let profile = bardo.profile().id.to_string();
    let mut saved = serde_json::Map::new();
    for provider in Provider::with_keys().filter(|provider| has_one(*provider)) {
        let key = fixture_key(provider, &profile);
        bardo
            .save_provider_key(provider, &key)
            .map_err(|error| anyhow!("saving the {} key: {error:?}", provider.code()))?;
        saved.insert(provider.code().to_owned(), json!(key));
    }
    let noted = if projects {
        bardo.projects()?
    } else {
        Vec::new()
    };
    // A project of the showcase notes a key of its own, and only notes it:
    // without one, nothing it pays for can be asked.
    for project in noted {
        for status in bardo.project_keys(project.id) {
            let provider = status.key.provider;
            if matches!(status.key.state, KeyState::NotSet | KeyState::Saved { .. }) {
                continue;
            }
            if !has_one(provider) {
                bardo
                    .remove_project_key(project.id, provider)
                    .map_err(|error| anyhow!("the project's {} key: {error:?}", provider.code()))?;
                continue;
            }
            bardo
                .save_project_key(project.id, provider, &fixture_key(provider, &profile))
                .map_err(|error| anyhow!("the project's {} key: {error:?}", provider.code()))?;
        }
    }
    Ok(json!({ "profile": profile, "keys": saved }))
}

/// Made-up app credentials in each network's shape.
fn fixture_credentials(network: Network, profile: &str) -> (String, String) {
    let tail: String = profile
        .chars()
        .filter(char::is_ascii_hexdigit)
        .take(12)
        .collect();
    let digits: String = tail.bytes().map(|b| char::from(b'0' + b % 10)).collect();
    let id = match network {
        Network::YouTube => format!("e2e{tail}.apps.googleusercontent.com"),
        Network::InstagramReels => format!("1{digits}"),
        Network::TikTok => format!("sbawe2e{tail}"),
        _ => format!("e2e-client-{tail}"),
    };
    (id, format!("e2e-secret-{}-{tail}", network.code()))
}

/// Takes away the keys `save-keys` saved for `providers`.
fn remove_keys(bardo: &mut Bardo, providers: &[String]) -> anyhow::Result<Value> {
    for code in providers {
        let provider: Provider = code.parse()?;
        bardo
            .remove_provider_key(provider)
            .map_err(|error| anyhow!("removing the {code} key: {error:?}"))?;
    }
    Ok(json!({ "removed": providers }))
}

/// Saves app credentials for every network Bardo signs in to. Prints them.
fn save_app_credentials(bardo: &mut Bardo) -> anyhow::Result<Value> {
    if !bardo.privacy_accepted() {
        bardo.accept_privacy_policy()?;
    }
    let profile = bardo.profile().id.to_string();
    let mut saved = serde_json::Map::new();
    for network in Network::sign_in_networks() {
        let (id, secret) = fixture_credentials(network, &profile);
        bardo
            .save_app_credentials(network, &id, &secret)
            .map_err(|error| anyhow!("saving {} app credentials: {error:?}", network.code()))?;
        saved.insert(
            network.code().to_owned(),
            json!({ "id": id, "secret": secret }),
        );
    }
    Ok(json!({ "profile": profile, "app_credentials": saved }))
}

/// A channel with an account whose handle a diagnostic must hide.
fn seed_channel(bardo: &Bardo) -> anyhow::Result<Value> {
    let channel = bardo
        .create_channel(ChannelDraft {
            name: CHANNEL_NAME.into(),
            niche: "space history".into(),
            themes: vec!["Apollo".into()],
            aesthetic_notes: "archival".into(),
            language: ContentLanguage::English,
            country: Country::UnitedStates,
            default_persona: None,
            clip_model: None,
            take_model: None,
            picture_model: None,
            text_model: None,
            checker: None,
            reviews: Default::default(),
            propose_maps: None,
            caption_style: Default::default(),
            caption_highlight: Default::default(),
            transition: Default::default(),
            format: Default::default(),
            motion: Default::default(),
            thumbnail_look: Default::default(),
            production: Default::default(),
            style: Default::default(),
            clip_fit: Default::default(),
            stretch_limit: Default::default(),
            clip_drafts: false,
            research_depth: None,
            finish: bardo_domain::Finish::None,
            graphics: None,
            propose_composed: None,
            propose_custom: None,
        })
        .map_err(|error| anyhow!("creating the channel: {error:?}"))?;
    bardo
        .add_network_account(
            channel.id,
            Network::InstagramReels,
            NetworkAccountDraft {
                handle: ACCOUNT_HANDLE.into(),
                ..NetworkAccountDraft::default()
            },
        )
        .map_err(|error| anyhow!("adding the account: {error:?}"))?;
    Ok(json!({ "channel": CHANNEL_NAME, "handle": ACCOUNT_HANDLE }))
}

/// Exports everything the export list ticks by default.
fn export_settings(bardo: &Bardo, file: &str, password: &str) -> anyhow::Result<Value> {
    let ticked: Vec<_> = bardo
        .settings_to_export()
        .into_iter()
        .filter(|choice| choice.ticked)
        .collect();
    let items: Vec<_> = ticked.iter().map(|choice| choice.item).collect();
    let password = SettingsPassword::choose(password, password)
        .map_err(|error| anyhow!("the password: {error:?}"))?;
    let written = bardo
        .export_settings(&items, password, PathBuf::from(file))
        .and_then(|export| export.run())
        .map_err(|error| anyhow!("exporting: {error:?}"))?;
    Ok(json!({
        "file": written,
        "items": ticked.iter().map(|choice| choice.label.clone()).collect::<Vec<_>>(),
    }))
}

/// Opens the file with `password`; when it opens, lists what it holds and
/// what each would do here, then brings in what the list ticks.
fn import_settings(bardo: &mut Bardo, file: &str, password: &str) -> anyhow::Result<Value> {
    let opened = match bardo
        .open_settings_file(PathBuf::from(file), SettingsPassword::typed(password))
        .run()
    {
        Ok(opened) => opened,
        Err(error) => {
            return Ok(json!({
                "opened": false,
                "message": bardo.text(error.message()).into_owned(),
            }));
        }
    };
    let choices = bardo.settings_to_import(&opened);
    let listed: Vec<Value> = choices
        .iter()
        .map(|choice| {
            json!({
                "label": choice.label,
                "effect": match choice.effect {
                    Some(ItemEffect::Adds) => "adds",
                    Some(ItemEffect::Replaces) => "replaces",
                    None => "none",
                },
                "ticked": choice.ticked,
            })
        })
        .collect();
    let ticked: Vec<_> = choices
        .iter()
        .filter(|choice| choice.ticked)
        .map(|choice| choice.item)
        .collect();
    let outcome = bardo.import_settings(&opened, &ticked);
    Ok(json!({
        "opened": true,
        "listed": listed,
        "brought": outcome.brought.len(),
        "failed": outcome.failed.iter().map(|(choice, _)| choice.label.clone()).collect::<Vec<_>>(),
        "profile": bardo.profile().id.to_string(),
    }))
}

/// Writes a diagnostic export to `zip`, as Settings › About does.
fn diagnostics(bardo: &Bardo, zip: &str) -> anyhow::Result<Value> {
    let logs = bardo_app::logging::logs_dir().context("no logs folder")?;
    let display = bardo_app::DisplayInfo {
        gpu: None,
        renderer: "DirectX 11".into(),
        theme: bardo.ui_theme().resolve(bardo_domain::ThemeMode::Light),
    };
    let export = bardo.diagnostics(&logs, &display);
    let entries = export.entries();
    let written = export.write_to(Path::new(zip));
    Ok(json!({
        "entries": entries,
        "written": written.is_ok(),
        "error": written.err().map(|error| error.to_string()),
        "logs": logs,
    }))
}

/// Settings › Publishing: on, off, or Start now.
fn agent(bardo: &mut Bardo, step: &str) -> anyhow::Result<Value> {
    let work = match step {
        "on" => bardo.set_background_agent(true)?,
        "off" => bardo.set_background_agent(false)?,
        "start" => bardo.start_background_agent(),
        _ => bail!("{USAGE}"),
    };
    let result = work.run();
    if result.is_err() && step == "on" {
        bardo.background_agent_not_set_up()?;
    }
    Ok(json!({
        "error": result.err().map(|error| error.to_string()),
        "agent": agent_status(bardo.background_agent()),
    }))
}

/// Settings › Back up…, waiting for the job.
fn backup(bardo: &Bardo, zip: &str, media: bool) -> anyhow::Result<Value> {
    let job = bardo
        .start_backup(PathBuf::from(zip), media)
        .map_err(|error| anyhow!("starting the backup: {error:?}"))?;
    Ok(json!({ "job": wait_for(bardo, job)? }))
}

/// Settings › Restore…: reviews the backup, then restores it up to the
/// restart that puts it in place.
fn restore(bardo: &Bardo, zip: &str) -> anyhow::Result<Value> {
    let review = bardo
        .backup_check(PathBuf::from(zip))
        .run()
        .map_err(|error| anyhow!("reviewing the backup: {error:?}"))?;
    let job = match bardo.start_restore(&review) {
        Ok(job) => job,
        Err(error) => {
            return Ok(json!({
                "started": false,
                "refused": format!("{error:?}"),
                "active_jobs": active_jobs(bardo),
            }));
        }
    };
    let finished = wait_for(bardo, job)?;
    Ok(json!({
        "started": true,
        "job": finished,
        "restart_needed": bardo.backup_view().restart_needed,
    }))
}

/// The jobs queued or running, for a check that failed because of one.
fn active_jobs(bardo: &Bardo) -> Vec<Value> {
    bardo
        .jobs()
        .iter()
        .filter(|job| job.state().is_active())
        .map(|job| {
            json!({
                "kind": job.kind().code(),
                "state": job.state().code(),
                "attempts": job.attempts(),
                "failure": job.failure().map(|failure| format!("{failure:?}")),
                "held_elsewhere": bardo.job_runs_elsewhere(job.id()),
            })
        })
        .collect()
}

/// Waits for `id`'s handler to return in this process. A cancelled job
/// reads cancelled at once, and its handler cleans up after it (a render
/// removes its partial file), so what is on disk is the end state only
/// after this.
fn wait_for_handler(bardo: &Bardo, id: JobId) -> anyhow::Result<()> {
    let deadline = Instant::now() + JOB_PATIENCE;
    while bardo.job_runs_here(id) {
        if Instant::now() > deadline {
            bail!("the job's handler did not return within {JOB_PATIENCE:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// Whether this would be the only window: Bardo's window takes the same
/// lock at start.
fn window_lock() -> anyhow::Result<()> {
    let paths = DataPaths::local_default()?;
    let sole = bardo_storage::lock_window(&paths, Duration::ZERO)?.is_some();
    println!("{}", json!({ "sole": sole }));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROFILE: &str = "5f0c2a1e-8d3b-4c7a-9e21-0a1b2c3d4e5f";

    #[test]
    fn every_fixture_key_is_one_bardo_accepts() {
        for provider in Provider::with_keys() {
            let key = fixture_key(provider, PROFILE);
            bardo_domain::ApiKey::parse(provider, &key)
                .unwrap_or_else(|error| panic!("{}: {error:?}", provider.code()));
        }
    }

    #[test]
    fn every_fixture_credential_is_one_bardo_accepts() {
        for network in Network::sign_in_networks() {
            let (id, secret) = fixture_credentials(network, PROFILE);
            bardo_domain::AppCredentials::parse(network, &id, &secret)
                .unwrap_or_else(|error| panic!("{}: {error:?}", network.code()));
        }
    }

    #[test]
    fn fixture_secrets_differ_per_profile() {
        let other = "9a8b7c6d-0000-4000-8000-000000000000";
        assert_ne!(
            fixture_key(Provider::Claude, PROFILE),
            fixture_key(Provider::Claude, other)
        );
    }

    #[test]
    fn the_task_runs_the_bardo_beside_this_program() {
        let program = Path::new("dir").join("bardo-e2e");
        assert_eq!(
            bardo_beside(&program).file_stem().unwrap(),
            "bardo",
            "the agent is Bardo itself"
        );
        assert_eq!(bardo_beside(&program).parent(), program.parent());
    }
}
