//! Guided tours' progress (issue #105): which tours a profile was offered,
//! where it left one, and which content version it saw. What a tour says
//! and points at lives in the app; only the user's progress is kept.

use std::sync::Arc;
use std::time::SystemTime;

use crate::{ProfileId, RepositoryError};

/// A guided tour, as its progress is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TourId {
    /// The first-run tour of the navigation and the first steps.
    Welcome,
    /// The Overview screen's tour: the videos in progress and their next
    /// steps, the ideas waiting and the project's channels.
    Overview,
    /// The global library's tour: its tabs.
    Library,
    /// The Research screen's tour.
    Research,
    /// The Themes screen's tour.
    Themes,
    /// The Performance screen's tour.
    Performance,
    /// The Projects screen's tour: the project, its narrator and stages.
    Projects,
    /// The Dossier stage's tour: what is known about the video's topic.
    Dossier,
    /// The Brief stage's tour: what an ad says about its product.
    Brief,
    /// The Highlight stage's tour: what a highlight's video was cut from
    /// and whom it credits (#709).
    Highlight,
    /// The Script stage's tour.
    Script,
    /// The Narration stage's tour.
    Narration,
    /// The Capture stage's tour.
    Capture,
    /// The Scenes stage's tour.
    Scenes,
    /// The Clips stage's tour.
    Clips,
    /// The Personas screen's tour.
    Personas,
    /// The World screen's tour: the characters, their appearance and
    /// notes, their reference pictures and keeping the world tidy.
    World,
    /// The Styles screen's tour: the visual catalog and a learned style's
    /// sections, render line and sharing (#382).
    Styles,
    /// The Products screen's tour: the brief, the pictures and the logo.
    Products,
    /// The Products screen's second tour: a product's sheet, filling it
    /// and its claims.
    ProductSheet,
    /// The Products screen's third tour: a product's ad angles.
    ProductAngles,
    /// The Templates screen's tour.
    Templates,
    /// The editor's tour: playback, the tracks and cutting.
    Editor,
    /// The editor's second tour: the mix, captions, framing, cut
    /// suggestions and leaving to render.
    EditorMore,
    /// The Render stage's tour.
    Render,
    /// The Channels screen's tour.
    Channels,
    /// The Accounts screen's tour: network accounts and connecting them.
    Accounts,
    /// The tour of Settings › Networks: the networks' app credentials.
    Networks,
    /// The Publish stage's tour.
    Publish,
    /// The missed posts list's tour.
    Missed,
    /// The Costs screen's tour: the month, budgets and rates.
    Costs,
    /// The Jobs panel's tour.
    Jobs,
    /// The tour of Settings › Keys and plans.
    Keys,
    /// The tour of Settings › Appearance.
    Appearance,
    /// Settings › Who does the work: the providers, the models and the
    /// routes (#906).
    WorkSettings,
    /// Settings › Language and help: the language, *Ask Bardo* and the
    /// hints (#906).
    LanguageSettings,
    /// The tour of Settings › Metrics: when metrics sync by themselves.
    MetricsSync,
    /// The tour of Settings › Publishing: the background agent.
    BackgroundAgent,
    /// The tour of Settings › About: the version, FFmpeg, the notices and
    /// the diagnostics export.
    About,
    /// The tour of Settings › Backup: backing up, automatic backups and
    /// restoring.
    Backup,
    /// Settings › Storage: the base folder new projects' folders go in.
    Storage,
    /// Settings › Dossier: the default research depth (#436).
    DossierSettings,
    /// Settings › Checks: when the reuse, excerpts, variety and pacing
    /// checks say something (#878).
    ChecksSettings,
    /// Dossier, part 2: researching the topic, its questions and runs
    /// (#436).
    DossierResearch,
    /// Dossier, part 3: the Media tab's declared imports (#439), media
    /// terms and pool (#440).
    DossierMedia,
    /// Settings › Media banks (#440).
    MediaBanks,
    /// Settings › Motion guides: the renderers and the default (#624).
    MotionGuideSettings,
    /// Settings › Custom scenes: the browsers that film them (#742).
    CustomSceneSettings,
    /// Settings › 3D scenes: Blender and its test (#734).
    ThreeDSettings,
    /// The Highlights place: source videos and their credit (#705).
    Highlights,
    /// Settings › This project: the open project's own keys and budgets.
    ProjectKeys,
}

impl TourId {
    pub const ALL: [TourId; 51] = [
        TourId::Welcome,
        TourId::Overview,
        TourId::Library,
        TourId::Research,
        TourId::Themes,
        TourId::Performance,
        TourId::Projects,
        TourId::Dossier,
        TourId::Brief,
        TourId::Highlight,
        TourId::Script,
        TourId::Narration,
        TourId::Capture,
        TourId::Scenes,
        TourId::Clips,
        TourId::Personas,
        TourId::World,
        TourId::Styles,
        TourId::Products,
        TourId::ProductSheet,
        TourId::ProductAngles,
        TourId::Templates,
        TourId::Editor,
        TourId::EditorMore,
        TourId::Render,
        TourId::Channels,
        TourId::Accounts,
        TourId::Networks,
        TourId::Publish,
        TourId::Missed,
        TourId::Costs,
        TourId::Jobs,
        TourId::Keys,
        TourId::Appearance,
        TourId::WorkSettings,
        TourId::LanguageSettings,
        TourId::MetricsSync,
        TourId::BackgroundAgent,
        TourId::About,
        TourId::Backup,
        TourId::Storage,
        TourId::ProjectKeys,
        TourId::DossierSettings,
        TourId::ChecksSettings,
        TourId::DossierResearch,
        TourId::DossierMedia,
        TourId::MediaBanks,
        TourId::MotionGuideSettings,
        TourId::CustomSceneSettings,
        TourId::ThreeDSettings,
        TourId::Highlights,
    ];

    pub fn code(self) -> &'static str {
        match self {
            TourId::Welcome => "welcome",
            TourId::Overview => "overview",
            TourId::Library => "library",
            TourId::Research => "research",
            TourId::Themes => "themes",
            TourId::Performance => "performance",
            TourId::Projects => "projects",
            TourId::Dossier => "dossier",
            TourId::Brief => "brief",
            TourId::Highlight => "highlight",
            TourId::Script => "script",
            TourId::Narration => "narration",
            TourId::Capture => "capture",
            TourId::Scenes => "scenes",
            TourId::Clips => "clips",
            TourId::Personas => "personas",
            TourId::World => "world",
            TourId::Styles => "styles",
            TourId::Products => "products",
            TourId::ProductSheet => "products-sheet",
            TourId::ProductAngles => "products-angles",
            TourId::Templates => "templates",
            TourId::Editor => "editor",
            TourId::EditorMore => "editor-more",
            TourId::Render => "render",
            TourId::Channels => "channels",
            TourId::Accounts => "accounts",
            TourId::Networks => "networks",
            TourId::Publish => "publish",
            TourId::Missed => "missed",
            TourId::Costs => "costs",
            TourId::Jobs => "jobs",
            TourId::Keys => "keys",
            TourId::Appearance => "appearance",
            TourId::WorkSettings => "work-settings",
            TourId::LanguageSettings => "language-settings",
            TourId::MetricsSync => "metrics-sync",
            TourId::BackgroundAgent => "background-agent",
            TourId::About => "about",
            TourId::Backup => "backup",
            TourId::Storage => "storage",
            TourId::ProjectKeys => "project-keys",
            TourId::DossierSettings => "dossier-settings",
            TourId::ChecksSettings => "checks-settings",
            TourId::DossierResearch => "dossier-research",
            TourId::DossierMedia => "dossier-media",
            TourId::MediaBanks => "media-banks",
            TourId::MotionGuideSettings => "motion-guide-settings",
            TourId::CustomSceneSettings => "custom-scene-settings",
            TourId::ThreeDSettings => "3d-scene-settings",
            TourId::Highlights => "highlights",
        }
    }

    /// The tour stored as `code`; `None` for one this version does not know
    /// (removed later, or from a newer version), whose progress is ignored.
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tour| tour.code() == code)
    }
}

/// Where a profile stands with one tour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TourState {
    /// Offered and put off with "Not now": offered again next time.
    Offered,
    /// Started and not finished; "Resume tour" goes back to its last step.
    InProgress,
    /// Finished.
    Completed,
    /// Skipped, or "Don't show again": never offered on its own again.
    Dismissed,
}

impl TourState {
    pub const ALL: [TourState; 4] = [
        TourState::Offered,
        TourState::InProgress,
        TourState::Completed,
        TourState::Dismissed,
    ];

    pub fn code(self) -> &'static str {
        match self {
            TourState::Offered => "offered",
            TourState::InProgress => "in_progress",
            TourState::Completed => "completed",
            TourState::Dismissed => "dismissed",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|state| state.code() == code)
    }
}

/// One profile's progress through one tour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TourProgress {
    pub profile: ProfileId,
    pub tour: TourId,
    /// The tour's content version when this was saved. A tour whose
    /// content version is higher reads as new again; it never restarts on
    /// its own.
    pub version: u32,
    pub state: TourState,
    /// The step shown last, from 0.
    pub last_step: u32,
    pub updated_at: SystemTime,
}

/// Where tour progress is kept, per profile.
pub trait TourProgressRepository {
    /// Every tour the profile has progress in, in no order.
    fn tour_progress(&self, profile: ProfileId) -> Result<Vec<TourProgress>, RepositoryError>;

    /// Inserts or replaces the progress of `progress.tour`.
    fn save_tour_progress(&self, progress: &TourProgress) -> Result<(), RepositoryError>;

    /// Forgets every tour's progress for the profile ("Reset tours").
    fn reset_tour_progress(&self, profile: ProfileId) -> Result<(), RepositoryError>;
}

impl<T: TourProgressRepository + ?Sized> TourProgressRepository for Arc<T> {
    fn tour_progress(&self, profile: ProfileId) -> Result<Vec<TourProgress>, RepositoryError> {
        (**self).tour_progress(profile)
    }

    fn save_tour_progress(&self, progress: &TourProgress) -> Result<(), RepositoryError> {
        (**self).save_tour_progress(progress)
    }

    fn reset_tour_progress(&self, profile: ProfileId) -> Result<(), RepositoryError> {
        (**self).reset_tour_progress(profile)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_round_trip() {
        for tour in TourId::ALL {
            assert_eq!(TourId::from_code(tour.code()), Some(tour));
        }
        for state in TourState::ALL {
            assert_eq!(TourState::from_code(state.code()), Some(state));
        }
        assert_eq!(TourId::from_code("editor-2030"), None);
        assert_eq!(TourState::from_code("paused"), None);
    }
}
