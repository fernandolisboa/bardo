//! What the places that need a channel or an open project show without
//! one (#869): the same words and the same button everywhere, with the
//! place's own icon and reason.

use bardo_app::bardo_domain::Project;
use bardo_app::{Bardo, Destination, GuidePlace, Text};
use gpui_kit::{AnyElement, App, IntoElement as _};

use crate::guide::{self, Begin};
use crate::icons;
use crate::kit;
use crate::parts::{Action, EmptyState};
use crate::shell::tr;

/// A place that needs a channel: `why` says what for. With no project
/// open the way on is to open one, unless the profile has none, where the
/// first channel makes it.
pub fn no_channel(bardo: &Bardo, place: Destination, why: Text) -> EmptyState {
    if must_open_project(bardo) {
        return no_project(bardo, place, why);
    }
    let title = if bardo.open_project().ok().flatten().is_some() {
        Text::EmptyProjectNoChannel
    } else {
        Text::EmptyNoChannel
    };
    EmptyState::new(icons::destination(place), tr(bardo, title))
        .why(tr(bardo, why))
        .action(create_channel(bardo))
}

/// A place that shows what a project holds, with none open: `why` says
/// what it would show.
pub fn no_project(bardo: &Bardo, place: Destination, why: Text) -> EmptyState {
    let (title, action) = if has_project(bardo) {
        (Text::EmptyNoProject, open_project(bardo))
    } else {
        (Text::OverviewNoProject, create_channel(bardo))
    };
    EmptyState::new(icons::destination(place), tr(bardo, title))
        .why(tr(bardo, why))
        .action(action)
}

/// What makes the first channel: its form, or the switcher where a project
/// has to be open first.
pub fn first_channel(bardo: &Bardo) -> Action {
    if must_open_project(bardo) {
        open_project(bardo)
    } else {
        create_channel(bardo)
    }
}

/// `state` as all its page holds.
pub fn page(state: EmptyState, cx: &App) -> AnyElement {
    kit::empty_state(state.page(), cx).into_any_element()
}

/// Whether a channel can only be made once a project is open: with none
/// at all, the first channel makes it.
pub fn must_open_project(bardo: &Bardo) -> bool {
    bardo.open_project().ok().flatten().is_none() && has_project(bardo)
}

/// Whether the switcher has a project to open: an archived one is not, and
/// with none the first channel makes one, *No project* open or not.
fn has_project(bardo: &Bardo) -> bool {
    bardo
        .projects()
        .is_ok_and(|projects| projects.iter().any(Project::is_active))
}

/// *Create a channel*: Channels, on the form of a new one.
pub fn create_channel(bardo: &Bardo) -> Action {
    Action::on(
        "empty-create-channel",
        tr(bardo, Text::EmptyCreateChannel),
        kit::Lead::NextStep,
        |_, window, cx| guide::begin(Begin::Channel, window, cx),
    )
}

/// *Open a project*: the switcher beside the logo, open.
fn open_project(bardo: &Bardo) -> Action {
    Action::on(
        "empty-open-project",
        tr(bardo, Text::EmptyOpenProject),
        kit::Lead::NextStep,
        |_, window, cx| guide::begin(Begin::Project, window, cx),
    )
}

/// A button that opens `place`, which fills the empty one.
pub fn open(bardo: &Bardo, label: Text, place: GuidePlace) -> Action {
    Action::on(
        "empty-open-place",
        tr(bardo, label),
        kit::Lead::NextStep,
        move |_, window, cx| guide::go(place, window, cx),
    )
}
