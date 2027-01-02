//! Bardo desktop entry point: opens the main window over `bardo_app::Bardo`,
//! or, with `--agent`, runs the background publishing agent without one.
//! The uninstaller runs it with `--uninstall` (issue #135).

// No console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounts;
mod ad_angles;
mod amounts;
#[cfg(test)]
mod answer_keys_tests;
mod appearance;
mod appearance_choices;
mod appearance_panel;
mod aside;
#[cfg(test)]
mod attention_tests;
mod backup;
mod batches;
mod brand;
mod browsers;
mod caption_languages;
mod channels;
mod command_palette;
mod costs;
#[cfg(test)]
mod covered_tests;
mod dossier;
mod dossier_media;
mod editor;
mod empties;
#[cfg(test)]
mod empty_tests;
mod findings;
#[cfg(test)]
mod first_steps_tests;
#[cfg(test)]
mod form_tests;
mod graphics;
mod guide;
mod guide_screen;
#[cfg(test)]
mod headless;
mod highlights;
mod icons;
mod jobs;
#[cfg(test)]
mod journey_defects_tests;
#[cfg(test)]
mod keep_editing_tests;
mod kit;
#[cfg(test)]
mod last_defects_tests;
mod layout;
#[cfg(test)]
pub(crate) mod leading_tests;
mod leaving;
#[cfg(test)]
mod leaving_fields_tests;
#[cfg(test)]
mod leaving_project_tests;
#[cfg(test)]
mod leaving_tests;
mod library;
#[cfg(test)]
mod list_keys_tests;
#[cfg(test)]
mod lost_click_tests;
mod media_banks;
mod media_pool;
mod metrics;
mod miniatures;
mod missed;
mod model_picker;
mod narrated;
#[cfg(test)]
mod narrow_panel_tests;
#[cfg(test)]
mod navigation_tests;
mod network_accounts;
mod overview;
#[cfg(test)]
mod page_edge;
#[cfg(test)]
mod palette_tests;
mod parts;
mod performance;
mod persona_look;
mod personas;
mod picture_picker;
#[cfg(test)]
mod place_tours_tests;
#[cfg(test)]
mod polish_tests;
mod pose_sheet;
#[cfg(test)]
mod pressed_tests;
mod priced_picker;
mod privacy;
mod product_concept;
mod product_cutout;
mod product_sheet;
mod products;
mod project_keys;
mod project_switcher;
mod projects;
#[cfg(test)]
mod reach_tests;
#[cfg(test)]
mod record_defects_tests;
#[cfg(test)]
mod record_head_tests;
#[cfg(test)]
mod refusal_tests;
mod removal;
#[cfg(test)]
mod removal_tests;
mod research;
mod run_ahead;
mod runs_ahead;
#[cfg(test)]
mod scored_defects_tests;
mod settings;
mod settings_transfer;
mod sharing;
mod shell;
#[cfg(feature = "showcase")]
mod showcase;
#[cfg(test)]
mod small_defects_tests;
mod sound;
mod spend;
#[cfg(test)]
mod steady_rows_tests;
mod storage;
mod style_in_use;
mod style_reference;
mod styles;
mod templates;
#[cfg(test)]
mod text_roles;
mod themes;
mod title_bar;
#[cfg(test)]
mod title_tests;
mod touches;
mod tour;
#[cfg(test)]
mod tree;
#[cfg(test)]
mod tree_tests;
#[cfg(test)]
mod two_forms_tests;
mod updates;
mod variety;
mod views_chart;
mod who_appears;
#[cfg(test)]
mod who_writes_tests;
#[cfg(test)]
mod wide_tests;
mod world;

use anyhow::Context as _;
use bardo_app::{Bardo, Providers, Repositories};
use bardo_storage::{DataPaths, Database};
use gpui_kit::{
    App, AppContext as _, Bounds, SharedString, TitlebarOptions, WindowBounds, WindowOptions, size,
};

use crate::shell::Shell;

/// Bardo's local storage, as both the app and the agent open it.
fn repositories(paths: DataPaths) -> anyhow::Result<Repositories> {
    let db_path = bardo_storage::default_database_path()?;
    let db = Database::open(&db_path)
        .with_context(|| format!("opening the database at {}", db_path.display()))?;
    let secrets = bardo_storage::platform_secret_store()?;
    let connection_secrets = bardo_storage::platform_connection_secrets()?;
    let exports = bardo_storage::LocalExportFiles::new(bardo_storage::default_exports_dir());
    let voice_samples =
        bardo_storage::LocalVoiceSamples::new(bardo_storage::default_voice_samples_dir()?);
    Ok(Repositories::local(
        db,
        secrets,
        connection_secrets,
        bardo_storage::platform_bank_keys()?,
        Box::new(exports),
        Box::new(voice_samples),
        paths,
    ))
}

/// The background agent: sends scheduled posts until the user turns it
/// off. It exits at once when it is off, or another agent runs.
fn run_agent() -> anyhow::Result<()> {
    let paths = DataPaths::local_default()?;
    // A restore waits to be put in place at Bardo's next start: the
    // database must stay closed until then (ADR-0010).
    if bardo_storage::restore_pending(&paths) {
        return Ok(());
    }
    let Some(agent) = Bardo::start_agent(repositories(paths)?, Providers::live())? else {
        return Ok(());
    };
    if let Some(log_path) = bardo_app::logging::agent_log_path() {
        let _ = bardo_app::logging::init(&log_path, agent.redactor());
    }
    tracing::info!("the background agent starts");
    agent.run_agent();
    Ok(())
}

/// The smallest the main window goes, in px of the screen, at every
/// interface size: a size above 100% gives way in a window this small
/// (`InterfaceSize::shown_in`).
const MIN_WIDTH: f32 = 640.;
const MIN_HEIGHT: f32 = 600.;

/// How long a start waits for a window on its way out to let go of the
/// data, as when Bardo restarts after a restore.
const WINDOW_WAIT: std::time::Duration = std::time::Duration::from_secs(15);

/// The argument the uninstaller runs `bardo` with.
const UNINSTALL_ARGUMENT: &str = "--uninstall";

/// Before the uninstaller removes the program: the background agent is
/// turned off, its task removed, and a running agent has stopped. A
/// machine where Bardo never opened gets no database from it.
fn uninstall() -> anyhow::Result<()> {
    if !bardo_storage::default_database_path()?.exists() {
        let task = bardo_storage::platform_agent_task();
        if task.is_registered()? {
            task.remove()?;
        }
        return Ok(());
    }
    Bardo::uninstall(repositories(DataPaths::local_default()?)?)?;
    Ok(())
}

/// What the installer asked on a first install, read once and deleted.
fn apply_setup_choices(bardo: &mut Bardo) {
    let Ok(path) = bardo_storage::default_setup_choices_path() else {
        return;
    };
    match bardo_storage::take_setup_choices(&path) {
        Ok(Some(choices)) => {
            if let Err(error) = bardo.apply_setup_choices(&choices) {
                tracing::warn!("the installer's choices were not saved: {error}");
            }
        }
        Ok(None) => {}
        Err(error) => tracing::warn!("{error}"),
    }
}

fn main() -> anyhow::Result<()> {
    // Before anything opens the data: a copy built from source keeps its
    // own folders (ADR-0014), the agent and the uninstaller alike.
    bardo_storage::use_data_home(bardo_app::this_data_home());
    bardo_app::start_qa();
    if std::env::args().any(|arg| arg == bardo_storage::AGENT_ARGUMENT) {
        return run_agent();
    }
    if std::env::args().any(|arg| arg == UNINSTALL_ARGUMENT) {
        return uninstall();
    }
    let paths = DataPaths::local_default()?;
    // One window holds the data; a window restarting after a restore is
    // waited for. Another window leaves restores to the one holding it.
    let (_window_lock, sole) = match bardo_storage::lock_window(&paths, WINDOW_WAIT) {
        Ok(Some(lock)) => (Some(lock), true),
        Ok(None) => (None, false),
        // Without the lock file Bardo runs as it did, as the only window.
        Err(_) => (None, true),
    };
    if !sole {
        bardo_app::beside_another_window();
    }
    // A restore staged before the restart goes in place before the
    // database opens; it is logged once the log is up.
    let restored = sole
        .then(|| bardo_storage::apply_pending_restore(&paths))
        .flatten();
    let locale = sys_locale::get_locale();
    let mut bardo = Bardo::start(
        repositories(paths.clone())?,
        Providers::live(),
        locale.as_deref(),
    )?;
    // Started after the app so the saved keys are already masked. Without a
    // log file Bardo still runs; it only loses its diagnostics.
    if let Some(log_path) = bardo_app::logging::default_log_path() {
        let _ = bardo_app::logging::init(&log_path, bardo.redactor());
    }
    match restored {
        Some(outcome) if outcome.succeeded() => tracing::info!("put a restored backup in place"),
        Some(outcome) => tracing::warn!(
            "could not put the restored backup in place; the data is as it was: {}",
            outcome.failure.unwrap_or_default()
        ),
        None => {}
    }
    // The data a restore replaced, or a restore never finished, goes;
    // deleting a large media folder takes a while.
    if sole {
        std::thread::spawn(move || bardo_storage::clean_restore_leftovers(&paths));
    } else {
        tracing::info!("another Bardo window has the data open");
    }
    // The weekly automatic backup, when it is due.
    bardo.back_up_on_start();
    // Before the agent's upkeep below, which sets the task up when the
    // installer's answer turned it on.
    apply_setup_choices(&mut bardo);
    // Public post numbers catch up in the background when the profile's
    // setting says they are due.
    bardo.sync_metrics_on_start();
    // Product pictures kept before their see-through pixels were decided
    // as they came in are read once, off the UI thread (#320).
    std::thread::spawn(bardo.look_at_undecided_pictures());
    // Footage brought in before it had a map, or by a package, is looked
    // at once, off the UI thread (#477).
    std::thread::spawn(bardo.look_at_footage());
    // With the Claude plan first, its Claude Code is checked off the UI
    // thread, so the first text job knows at once whether it answers.
    if let Some(check) = bardo.claude_plan_check_at_start() {
        std::thread::spawn(move || check.run());
    }
    // Connections close to expiring are renewed off the UI thread.
    let renewal = bardo.connection_renewal();
    std::thread::spawn(move || renewal.run());
    // The background agent's task follows the setting: set up again when
    // it is on and not running, removed when it is off but left over.
    let upkeep = bardo.agent_upkeep();
    std::thread::spawn(move || {
        if let Err(error) = upkeep.run() {
            tracing::warn!("{error}");
        }
    });

    // The bundled icons (gpui-kit's default set and Bardo's extra ones);
    // without them icons draw nothing.
    gpui_kit::application()
        .with_assets(icons::BardoAssets)
        .run(move |cx: &mut App| {
            gpui_kit::init(cx);
            appearance::init(bardo.ui_style(), appearance::Choices::of(&bardo), cx);
            guide_screen::init(cx);
            command_palette::init(cx);
            kit::init_stops(cx);
            layout::follow(&bardo, cx);
            let title = SharedString::from(bardo.text(bardo_app::Text::AppName).into_owned());
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(
                        kit::fixed(appearance::OPENING_WINDOW.0),
                        kit::fixed(appearance::OPENING_WINDOW.1),
                    ),
                    cx,
                ))),
                // Bardo draws the title bar in the interface theme
                // (`title_bar`); the system keeps the title for the taskbar.
                titlebar: Some(TitlebarOptions {
                    title: Some(title),
                    appears_transparent: true,
                    ..Default::default()
                }),
                app_owns_titlebar_drag: true,
                // The narrowest window every screen is checked at in every
                // style: half of a 1920-pixel-wide screen at 100 % scale,
                // where Windows snaps two windows side by side (issue #151).
                // Laptop snap halves are narrower; issue #153 lowers it.
                window_min_size: Some(size(kit::fixed(MIN_WIDTH), kit::fixed(MIN_HEIGHT))),
                icon: brand::window_icon(),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, |window, cx| {
                let shell = cx.new(|cx| Shell::new(bardo, window, cx));
                #[cfg(feature = "showcase")]
                if let Some(folder) = showcase::folder() {
                    showcase::start(folder, shell.clone(), window, cx);
                }
                shell
            })
            .expect("failed to open the main window");
            cx.activate(true);
        });
    Ok(())
}
