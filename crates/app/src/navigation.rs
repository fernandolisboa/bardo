//! Where the user can go, grouped as the product is: the open project's
//! places, then the global library; jobs, costs, the guide and settings
//! sit apart. Every interface style shows the same places in this order; only where
//! it draws them changes.

use crate::Text;

/// A part of the navigation, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavSection {
    /// The open project's places.
    Project,
    /// What every project can use.
    Library,
}

impl NavSection {
    pub const ALL: [NavSection; 2] = [NavSection::Project, NavSection::Library];
}

/// A place the navigation leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Destination {
    /// The open project at a glance: its videos in progress with their
    /// next steps, the ideas waiting and its channels.
    Overview,
    Research,
    Themes,
    /// The project's videos and their stages.
    Videos,
    /// The long videos highlights are taken from (#705).
    Highlights,
    /// The project's world: the characters its videos pick, with their
    /// reference pictures.
    World,
    /// The visual styles Bardo draws in and the learned styles: ways of
    /// making videos, as written text (#382).
    Styles,
    /// The narrators (personas) that speak the videos.
    Narrators,
    /// The products to advertise, with their briefs and pictures.
    Products,
    Templates,
    Channels,
    Accounts,
    Performance,
    /// The global library: characters, narrators, products and templates every
    /// project can use, under tabs.
    Library,
    Jobs,
    Costs,
    /// Help: the tours, the shortcuts and the user guide.
    Guide,
    Settings,
}

/// An entry of the navigation: one place, or places shown under tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavEntry {
    Overview,
    /// Research and Themes.
    Ideas,
    Videos,
    Highlights,
    World,
    Styles,
    Narrators,
    Products,
    Templates,
    /// Channels and network accounts.
    ChannelsAndAccounts,
    Performance,
    Library,
}

impl NavEntry {
    /// Its places, the first one opened when nothing else was.
    pub fn places(self) -> &'static [Destination] {
        match self {
            NavEntry::Overview => &[Destination::Overview],
            NavEntry::Ideas => &[Destination::Research, Destination::Themes],
            NavEntry::Videos => &[Destination::Videos],
            NavEntry::Highlights => &[Destination::Highlights],
            NavEntry::World => &[Destination::World],
            NavEntry::Styles => &[Destination::Styles],
            NavEntry::Narrators => &[Destination::Narrators],
            NavEntry::Products => &[Destination::Products],
            NavEntry::Templates => &[Destination::Templates],
            NavEntry::ChannelsAndAccounts => &[Destination::Channels, Destination::Accounts],
            NavEntry::Performance => &[Destination::Performance],
            NavEntry::Library => &[Destination::Library],
        }
    }

    /// Whether its places show under tabs.
    pub fn has_tabs(self) -> bool {
        self.places().len() > 1
    }
}

/// A tab of the global library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LibraryTab {
    /// The global library's characters.
    World,
    /// The global learned styles, beside the visual catalog.
    Styles,
    Narrators,
    Products,
    Templates,
}

impl LibraryTab {
    pub const ALL: [LibraryTab; 5] = [
        LibraryTab::World,
        LibraryTab::Styles,
        LibraryTab::Narrators,
        LibraryTab::Products,
        LibraryTab::Templates,
    ];

    /// The tab's name in links (`bardo:go/library/products`).
    pub fn code(self) -> &'static str {
        match self {
            LibraryTab::World => "world",
            LibraryTab::Styles => "styles",
            LibraryTab::Narrators => "narrators",
            LibraryTab::Products => "products",
            LibraryTab::Templates => "templates",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tab| tab.code() == code)
    }

    /// The screen the tab shows: the same one the project's entry shows,
    /// until a project owns its own.
    pub fn place(self) -> Destination {
        match self {
            LibraryTab::World => Destination::World,
            LibraryTab::Styles => Destination::Styles,
            LibraryTab::Narrators => Destination::Narrators,
            LibraryTab::Products => Destination::Products,
            LibraryTab::Templates => Destination::Templates,
        }
    }

    /// The tab that shows `place`, if one does.
    pub fn of(place: Destination) -> Option<Self> {
        Self::ALL.into_iter().find(|tab| tab.place() == place)
    }
}

impl Destination {
    pub const ALL: [Destination; 18] = [
        Destination::Overview,
        Destination::Research,
        Destination::Themes,
        Destination::Videos,
        Destination::Highlights,
        Destination::World,
        Destination::Styles,
        Destination::Narrators,
        Destination::Products,
        Destination::Templates,
        Destination::Channels,
        Destination::Accounts,
        Destination::Performance,
        Destination::Library,
        Destination::Jobs,
        Destination::Costs,
        Destination::Guide,
        Destination::Settings,
    ];

    /// The navigation's sections and their entries.
    pub const SECTIONS: [(NavSection, &'static [NavEntry]); 2] = [
        (
            NavSection::Project,
            &[
                NavEntry::Overview,
                NavEntry::Ideas,
                NavEntry::Videos,
                NavEntry::Highlights,
                NavEntry::World,
                NavEntry::Styles,
                NavEntry::Narrators,
                NavEntry::Products,
                NavEntry::Templates,
                NavEntry::ChannelsAndAccounts,
                NavEntry::Performance,
            ],
        ),
        (NavSection::Library, &[NavEntry::Library]),
    ];

    /// The places outside the sections, always at hand.
    pub const PINNED: [Destination; 4] = [
        Destination::Jobs,
        Destination::Costs,
        Destination::Guide,
        Destination::Settings,
    ];

    /// Where the app opens: the open project's overview.
    pub const START: Destination = Destination::Overview;

    /// The entry that holds the place; `None` for the pinned ones.
    pub fn entry(self) -> Option<NavEntry> {
        Self::SECTIONS
            .iter()
            .flat_map(|(_, entries)| entries.iter())
            .find(|entry| entry.places().contains(&self))
            .copied()
    }

    /// The section the place belongs to; `None` for the pinned ones.
    pub fn section(self) -> Option<NavSection> {
        Self::SECTIONS
            .iter()
            .find(|(_, entries)| entries.iter().any(|entry| entry.places().contains(&self)))
            .map(|(section, _)| *section)
    }

    /// The place's name in links (`bardo:go/research`) and the user guide.
    pub fn code(self) -> &'static str {
        match self {
            Destination::Overview => "overview",
            Destination::Research => "research",
            Destination::Themes => "themes",
            Destination::Videos => "videos",
            Destination::Highlights => "highlights",
            Destination::World => "world",
            Destination::Styles => "styles",
            Destination::Narrators => "narrators",
            Destination::Products => "products",
            Destination::Templates => "templates",
            Destination::Channels => "channels",
            Destination::Accounts => "accounts",
            Destination::Performance => "performance",
            Destination::Library => "library",
            Destination::Jobs => "jobs",
            Destination::Costs => "costs",
            Destination::Guide => "guide",
            Destination::Settings => "settings",
        }
    }

    /// The place `code` names, older names included: `projects` is now
    /// Videos and `personas` Narrators.
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "projects" => Some(Destination::Videos),
            "personas" => Some(Destination::Narrators),
            code => Self::ALL.into_iter().find(|place| place.code() == code),
        }
    }
}

/// A tab of the Settings screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsTab {
    /// Each provider's API key and the plans that need none.
    Keys,
    /// Who does each kind of AI work: the providers, the models and the
    /// routes (#906).
    Work,
    Networks,
    /// Publishing while Bardo is closed: the background agent.
    Publishing,
    Appearance,
    /// The interface language, *Ask Bardo* and the hints (#906).
    Language,
    Metrics,
    /// How a dossier is researched: the default research depth (#436).
    Dossier,
    /// When Bardo says something about a video before it goes out: reused
    /// material, excerpts, variety and pacing (#878).
    Checks,
    /// The media banks a dossier's media is searched in: their switches,
    /// keys and *Test search* (#440).
    MediaBanks,
    /// The motion guide renderers, each on or off, and the default one
    /// (#624).
    MotionGuides,
    /// The browser custom scenes are filmed with (#742).
    CustomScenes,
    /// The Blender 3D scenes are drawn with, and its test (#734).
    ThreeD,
    /// Where media lives: the base folder new projects' folders go in.
    Storage,
    /// The open project's own API keys and budgets (#343).
    Project,
    /// Backing up and restoring Bardo's data.
    Backup,
    /// Bardo's version, the FFmpeg it ships and the third-party notices.
    About,
}

/// The groups the Settings list puts its places in (#906).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsSection {
    General,
    Ai,
    Production,
    Publishing,
    /// The open project's own settings.
    Project,
}

impl SettingsSection {
    pub const ALL: [SettingsSection; 5] = [
        SettingsSection::General,
        SettingsSection::Ai,
        SettingsSection::Production,
        SettingsSection::Publishing,
        SettingsSection::Project,
    ];

    pub fn label(self) -> Text {
        match self {
            SettingsSection::General => Text::SettingsGroupGeneral,
            SettingsSection::Ai => Text::SettingsGroupAi,
            SettingsSection::Production => Text::SettingsGroupProduction,
            SettingsSection::Publishing => Text::SettingsGroupPublishing,
            SettingsSection::Project => Text::SettingsGroupProject,
        }
    }
}

impl SettingsTab {
    /// Every place, in the order of their groups.
    pub const ALL: [SettingsTab; 17] = [
        SettingsTab::Appearance,
        SettingsTab::Language,
        SettingsTab::Storage,
        SettingsTab::Backup,
        SettingsTab::About,
        SettingsTab::Keys,
        SettingsTab::Work,
        SettingsTab::Checks,
        SettingsTab::Dossier,
        SettingsTab::MediaBanks,
        SettingsTab::MotionGuides,
        SettingsTab::CustomScenes,
        SettingsTab::ThreeD,
        SettingsTab::Networks,
        SettingsTab::Publishing,
        SettingsTab::Metrics,
        SettingsTab::Project,
    ];

    /// The tabs this copy of Bardo shows: all but one still switched off.
    pub fn offered() -> impl Iterator<Item = SettingsTab> {
        Self::ALL
            .into_iter()
            .filter(|tab| *tab != SettingsTab::ThreeD || crate::three_d_offered())
    }

    /// The tab's name in links (`bardo:go/settings/keys`).
    pub fn code(self) -> &'static str {
        match self {
            SettingsTab::Keys => "keys",
            SettingsTab::Work => "work",
            SettingsTab::Networks => "networks",
            SettingsTab::Publishing => "publishing",
            SettingsTab::Appearance => "appearance",
            SettingsTab::Language => "language",
            SettingsTab::Metrics => "metrics",
            SettingsTab::Dossier => "dossier",
            SettingsTab::Checks => "checks",
            SettingsTab::MediaBanks => "media-banks",
            SettingsTab::MotionGuides => "motion-guides",
            SettingsTab::CustomScenes => "custom-scenes",
            SettingsTab::ThreeD => "3d-scenes",
            SettingsTab::Storage => "storage",
            SettingsTab::Project => "project",
            SettingsTab::Backup => "backup",
            SettingsTab::About => "about",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tab| tab.code() == code)
    }

    /// The group its row stands in.
    pub fn group(self) -> SettingsSection {
        match self {
            SettingsTab::Appearance
            | SettingsTab::Language
            | SettingsTab::Storage
            | SettingsTab::Backup
            | SettingsTab::About => SettingsSection::General,
            SettingsTab::Keys | SettingsTab::Work | SettingsTab::Checks => SettingsSection::Ai,
            SettingsTab::Dossier
            | SettingsTab::MediaBanks
            | SettingsTab::MotionGuides
            | SettingsTab::CustomScenes
            | SettingsTab::ThreeD => SettingsSection::Production,
            SettingsTab::Networks | SettingsTab::Publishing | SettingsTab::Metrics => {
                SettingsSection::Publishing
            }
            SettingsTab::Project => SettingsSection::Project,
        }
    }

    /// The tab's name on the Settings screen.
    pub fn label(self) -> Text {
        match self {
            SettingsTab::Keys => Text::SettingsKeysTab,
            SettingsTab::Work => Text::SettingsWorkTab,
            SettingsTab::Networks => Text::SettingsNetworksTab,
            SettingsTab::Publishing => Text::SettingsPublishingTab,
            SettingsTab::Appearance => Text::SettingsAppearanceTab,
            SettingsTab::Language => Text::SettingsLanguageTab,
            SettingsTab::Metrics => Text::MetricsSettingsTab,
            SettingsTab::Dossier => Text::SettingsDossierTab,
            SettingsTab::Checks => Text::SettingsChecksTab,
            SettingsTab::MediaBanks => Text::SettingsMediaBanksTab,
            SettingsTab::MotionGuides => Text::SettingsMotionGuidesTab,
            SettingsTab::CustomScenes => Text::SettingsCustomScenesTab,
            SettingsTab::ThreeD => Text::SettingsThreeDTab,
            SettingsTab::Storage => Text::SettingsStorageTab,
            SettingsTab::Project => Text::SettingsProjectTab,
            SettingsTab::Backup => Text::SettingsBackupTab,
            SettingsTab::About => Text::SettingsAboutTab,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_settings_tab_has_a_name_of_its_own() {
        let labels: Vec<Text> = SettingsTab::ALL.iter().map(|tab| tab.label()).collect();
        for (ix, label) in labels.iter().enumerate() {
            assert!(!labels[ix + 1..].contains(label), "{label:?}");
        }
        assert_eq!(SettingsTab::About.label(), Text::SettingsAboutTab);
    }

    #[test]
    fn settings_places_follow_the_order_of_their_groups() {
        let groups: Vec<SettingsSection> = SettingsTab::ALL.iter().map(|tab| tab.group()).collect();
        let mut runs = groups.clone();
        runs.dedup();
        assert_eq!(runs, SettingsSection::ALL, "each group once, in order");
    }

    #[test]
    fn every_place_is_listed_once() {
        for place in Destination::ALL {
            let sectioned = Destination::SECTIONS
                .iter()
                .flat_map(|(_, entries)| entries.iter())
                .flat_map(|entry| entry.places().iter())
                .filter(|p| **p == place)
                .count();
            let pinned = Destination::PINNED.iter().filter(|p| **p == place).count();
            assert_eq!(sectioned + pinned, 1, "{place:?}");
        }
    }

    #[test]
    fn codes_read_back_and_old_names_still_land() {
        for place in Destination::ALL {
            assert_eq!(Destination::from_code(place.code()), Some(place));
        }
        for tab in SettingsTab::ALL {
            assert_eq!(SettingsTab::from_code(tab.code()), Some(tab));
        }
        for tab in LibraryTab::ALL {
            assert_eq!(LibraryTab::from_code(tab.code()), Some(tab));
            assert_eq!(LibraryTab::of(tab.place()), Some(tab));
        }
        assert_eq!(
            Destination::from_code("projects"),
            Some(Destination::Videos)
        );
        assert_eq!(
            Destination::from_code("personas"),
            Some(Destination::Narrators)
        );
        assert_eq!(
            Destination::from_code("research"),
            Some(Destination::Research)
        );
        assert_eq!(Destination::from_code("themes"), Some(Destination::Themes));
        assert_eq!(Destination::from_code("nowhere"), None);
    }

    #[test]
    fn the_project_comes_first_then_the_library() {
        assert_eq!(Destination::Overview.section(), Some(NavSection::Project));
        assert_eq!(Destination::Research.entry(), Some(NavEntry::Ideas));
        assert_eq!(Destination::Themes.entry(), Some(NavEntry::Ideas));
        assert_eq!(
            Destination::Accounts.entry(),
            Some(NavEntry::ChannelsAndAccounts)
        );
        assert_eq!(Destination::Library.section(), Some(NavSection::Library));
        assert_eq!(Destination::Costs.section(), None);
        assert_eq!(Destination::Guide.entry(), None);
        assert!(NavEntry::Ideas.has_tabs());
        assert!(!NavEntry::Videos.has_tabs());
        assert_eq!(
            Destination::SECTIONS.map(|(section, _)| section),
            NavSection::ALL
        );
        assert_eq!(Destination::START, Destination::Overview);
    }
}
