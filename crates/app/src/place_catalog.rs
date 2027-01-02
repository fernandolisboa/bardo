//! The place catalog (issue #418, ADR-0054): every place a link can open,
//! with its code, its name, what it needs and the anchors a pointer can
//! light there.
//!
//! The places are the guide's ([`GuidePlace`]: the screens, the stages of
//! a video, the Settings tabs and the global library's tabs) and *every
//! screen* (`app`), for what the window always shows: the project switcher
//! in the title bar and the navigation.
//!
//! A place's anchors are the ones its tours light, each named by the title
//! of the first step that lights it, plus the pointer-only anchors: controls
//! a screen tags for pointers without a tour step. The welcome tour's
//! anchors belong to *every screen*. The editor's anchors are left out: a
//! pointer to the editor opens it and lights nothing.
//!
//! What a place needs (an open project, an open video, or nothing) is
//! written per place, not derived from the navigation's groups: Settings ›
//! This project needs a project, and Videos needs none (with *No project*
//! open it lists the loose videos).
//!
//! The help answer (#420) checks the model's places and anchors against
//! this list, pointers (#419) open and light them, and the command palette
//! (#407) reads it for *go to any place*. It draws nothing.

use crate::{
    AppError, Bardo, Catalog, Control, Destination, GuidePlace, LibraryTab, NavSection,
    SettingsTab, Stage, Text, Tour, TourAnchor, TourPlace,
};

/// Every place a link can open: one of the guide's, or every screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CatalogPlace {
    /// What the window always shows, whatever the screen: the project
    /// switcher in the title bar and the navigation. Opening it opens
    /// nothing.
    EveryScreen,
    At(GuidePlace),
}

/// What a place needs before it can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlaceNeed {
    Nothing,
    /// An open project: the place shows the open project's work.
    Project,
    /// An open video, in a project or loose: a stage of it.
    Video,
}

/// What a place's needs are checked against: the app at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct PlaceState {
    /// A project is open (not *No project*, not none at all).
    pub project_open: bool,
    /// A video is open on Videos, in a project or loose.
    pub video_open: bool,
}

/// Why a place cannot be used now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlaceBlock {
    NoProject,
    NoVideo,
}

impl PlaceBlock {
    /// What the user is told, with where to go instead.
    pub fn message(self) -> Text {
        match self {
            PlaceBlock::NoProject => Text::PlaceNeedsProject,
            PlaceBlock::NoVideo => Text::PlaceNeedsVideo,
        }
    }
}

/// An anchor a pointer can light at a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaceAnchor {
    pub anchor: TourAnchor,
    /// The title of the first tour step that lights it, or a pointer-only
    /// anchor's own name.
    pub name: Text,
}

impl PlaceAnchor {
    pub fn code(&self) -> String {
        self.anchor.code()
    }
}

/// Controls a screen tags for pointers without a tour step, and the
/// places they are at. Add one where the help answers need to point at a
/// control no tour step lights; the screen tags it with `kit::anchor`.
const POINTER_ONLY: &[(GuidePlace, Control)] = &[
    // Until the first video, when Overview's tour has nothing to show.
    (
        GuidePlace::Screen(Destination::Overview),
        Control::OverviewFirstSteps,
    ),
    (
        GuidePlace::Screen(Destination::Highlights),
        Control::SourceLink,
    ),
    (
        GuidePlace::Screen(Destination::Highlights),
        Control::SourceActions,
    ),
    (
        GuidePlace::Screen(Destination::Highlights),
        Control::SourceRead,
    ),
    (
        GuidePlace::Screen(Destination::Highlights),
        Control::SourcePeople,
    ),
    (
        GuidePlace::Screen(Destination::Highlights),
        Control::SourceSearch,
    ),
    (
        GuidePlace::Screen(Destination::Highlights),
        Control::SourceHighlights,
    ),
    (
        GuidePlace::Screen(Destination::Highlights),
        Control::SourceResults,
    ),
    (
        GuidePlace::Screen(Destination::Products),
        Control::NewProduct,
    ),
    (
        GuidePlace::Library(LibraryTab::Products),
        Control::NewProduct,
    ),
    (
        GuidePlace::Screen(Destination::Styles),
        Control::StyleRenderLine,
    ),
    (
        GuidePlace::Library(LibraryTab::Styles),
        Control::StyleRenderLine,
    ),
    // The Styles tour holds its seven steps; a style's own actions,
    // behind the button beside its name, are named by pointers (#554).
    (GuidePlace::Screen(Destination::Styles), Control::StyleMenu),
    (GuidePlace::Library(LibraryTab::Styles), Control::StyleMenu),
    (
        GuidePlace::Settings(SettingsTab::Work),
        Control::AnalysisLimit,
    ),
    // *New ad…* beside *New loose video* (ADR-0064): the Videos tour
    // has no room for a step, and its loose videos step names it.
    (GuidePlace::Screen(Destination::Videos), Control::LooseNewAd),
    // The check of the post texts (#796): the Publish tour holds its seven
    // steps, and its metadata step names it.
    (
        GuidePlace::Stage(Stage::Publish),
        Control::PublishTextsCheck,
    ),
    // A draft's buttons under its clip (#604): the Clips tour's review step
    // names them, and lights the review.
    (GuidePlace::Stage(Stage::Clips), Control::ClipDrafts),
    // The choices of who does the work (#570) its tour has no step for.
    (
        GuidePlace::Settings(SettingsTab::Work),
        Control::SceneWriting,
    ),
    (
        GuidePlace::Settings(SettingsTab::Work),
        Control::PictureCheckModel,
    ),
    (
        GuidePlace::Settings(SettingsTab::Work),
        Control::ModelsPerVideo,
    ),
    (
        GuidePlace::Settings(SettingsTab::Work),
        Control::TranscriptionProvider,
    ),
    (
        GuidePlace::Settings(SettingsTab::Work),
        Control::NarrationModel,
    ),
    (
        GuidePlace::Settings(SettingsTab::Work),
        Control::VideoAnalysisProvider,
    ),
    // The Google AI plan's card (#577): the keys tour's plan step names
    // it; pointers light it on its own.
    (
        GuidePlace::Settings(SettingsTab::Keys),
        Control::GooglePlanCard,
    ),
    // The Google route under it (#578), named by pointers on its own.
    (
        GuidePlace::Settings(SettingsTab::Work),
        Control::GoogleRoute,
    ),
    // The ChatGPT plan's card and the OpenAI route under it (#590),
    // named by pointers on their own.
    (
        GuidePlace::Settings(SettingsTab::Keys),
        Control::ChatGptPlanCard,
    ),
    (
        GuidePlace::Settings(SettingsTab::Work),
        Control::OpenAiRoute,
    ),
    // The Appearance tour holds its seven steps; the scenes view is named
    // by pointers on its own (#395), and so are the sidebar, the start
    // screen, the scene chat and the title bar's Appearance
    // button (#404), and the interface size (#408).
    (
        GuidePlace::Settings(SettingsTab::Appearance),
        Control::AppearanceScenesView,
    ),
    (
        GuidePlace::Settings(SettingsTab::Appearance),
        Control::AppearanceSize,
    ),
    (
        GuidePlace::Settings(SettingsTab::Appearance),
        Control::AppearanceSidebar,
    ),
    (
        GuidePlace::Settings(SettingsTab::Appearance),
        Control::AppearanceStartScreen,
    ),
    (
        GuidePlace::Settings(SettingsTab::Appearance),
        Control::AppearanceChatPlacement,
    ),
    (
        GuidePlace::Settings(SettingsTab::Appearance),
        Control::AppearanceButton,
    ),
    // The Script tour's checks step lights the check every script has
    // (#790); pointers name the one against the dossier on their own
    // (#438).
    (
        GuidePlace::Stage(Stage::Script),
        Control::ScriptDossierCheck,
    ),
    // The Scenes tour holds its seven steps; a found scene's choice is
    // named by pointers on its own (#444).
    (GuidePlace::Stage(Stage::Scenes), Control::SceneFound),
    // Nor for Compose now, which shows only while a composed scene or
    // picture waits for its clip (#473).
    (GuidePlace::Stage(Stage::Scenes), Control::ComposeNow),
    // Nor for a custom scene's own parts (#742): the step on what a scene
    // shows tells of them.
    (GuidePlace::Stage(Stage::Scenes), Control::SceneCustom),
    (GuidePlace::Stage(Stage::Scenes), Control::SceneCustomWrite),
    (GuidePlace::Stage(Stage::Scenes), Control::SceneCustomClip),
    (GuidePlace::Stage(Stage::Scenes), Control::ScenesWriteCustom),
    // Nor for those of a 3D scene (#735), told of by the same step.
    (GuidePlace::Stage(Stage::Scenes), Control::SceneThreeD),
    (GuidePlace::Stage(Stage::Scenes), Control::SceneThreeDClip),
    (GuidePlace::Stage(Stage::Scenes), Control::SceneThreeDDraw),
    (GuidePlace::Stage(Stage::Scenes), Control::SceneThreeDMap),
    (GuidePlace::Stage(Stage::Scenes), Control::SceneThreeDModel),
    (
        GuidePlace::Stage(Stage::Scenes),
        Control::SceneThreeDWritten,
    ),
    (GuidePlace::Stage(Stage::Scenes), Control::SceneThreeDWrite),
    (GuidePlace::Stage(Stage::Scenes), Control::ScenesWriteThreeD),
    (GuidePlace::Stage(Stage::Scenes), Control::SceneThreeDGround),
    (GuidePlace::Stage(Stage::Scenes), Control::ScenesDrawThreeD),
    // Nor for the check of the pictures (#791): the step on the list, right
    // under it, tells of it.
    (GuidePlace::Stage(Stage::Scenes), Control::PictureCheck),
    (GuidePlace::Stage(Stage::Scenes), Control::ScenePlanCheck),
    (GuidePlace::Stage(Stage::Clips), Control::ClipCheck),
    // Nor has it a step for the switch between the table and the gallery,
    // which the Clips stage shows too (#395).
    (GuidePlace::Stage(Stage::Scenes), Control::ScenesViewSwitch),
    (GuidePlace::Stage(Stage::Clips), Control::ScenesViewSwitch),
    // The Clips tour holds its seven steps; a scene's motion guide, under
    // its camera motion, is named by pointers on its own (#625).
    (GuidePlace::Stage(Stage::Clips), Control::ClipMotionGuide),
    // The Publish tour holds its seven steps; the one on the networks
    // tells of the file that plays with each post (#905): in a narrow
    // window it is out of sight beside the texts (#962).
    (GuidePlace::Stage(Stage::Publish), Control::PublishVideo),
    // The Themes tour holds its seven steps; ideas in the line of a
    // learned style are named by pointers on their own (#391).
    (
        GuidePlace::Screen(Destination::Themes),
        Control::ThemesInLine,
    ),
    // The Videos tour has no room for more steps; the way back to the list
    // of videos is named by pointers on its own (#400), and so is *New
    // video*, which the step on the list tells of (#879).
    (GuidePlace::Screen(Destination::Videos), Control::VideoList),
    (GuidePlace::Screen(Destination::Videos), Control::NewVideo),
];

/// The pointer-only controls, each once: their names and what they do
/// are written for pointers' cards.
#[cfg(test)]
pub(crate) fn pointer_only_controls() -> impl Iterator<Item = Control> {
    POINTER_ONLY
        .iter()
        .enumerate()
        .filter(|(ix, (_, control))| POINTER_ONLY[..*ix].iter().all(|(_, c)| c != control))
        .map(|(_, (_, control))| *control)
}

impl CatalogPlace {
    /// The code of *every screen*.
    pub const EVERY_SCREEN: &'static str = "app";

    /// Every place, *every screen* first, then the guide's in its order.
    pub fn all() -> Vec<CatalogPlace> {
        std::iter::once(CatalogPlace::EveryScreen)
            .chain(GuidePlace::all().into_iter().map(CatalogPlace::At))
            .collect()
    }

    /// `app`, or the place's code as guide links write it (`products`,
    /// `videos/script`, `settings/keys`, `library/products`).
    pub fn code(self) -> String {
        match self {
            CatalogPlace::EveryScreen => Self::EVERY_SCREEN.to_owned(),
            CatalogPlace::At(place) => place.code(),
        }
    }

    /// The place `code` names; older names land as guide links' do.
    pub fn parse(code: &str) -> Option<CatalogPlace> {
        if code == Self::EVERY_SCREEN {
            return Some(CatalogPlace::EveryScreen);
        }
        // Only a listed place: the Guide screen opens no pointer.
        GuidePlace::parse(code)
            .filter(|place| GuidePlace::all().contains(place))
            .map(CatalogPlace::At)
    }

    /// The parts of its name, as the navigation shows them: the screen,
    /// then the stage or the tab.
    pub fn name_parts(self) -> Vec<Text> {
        let place = match self {
            CatalogPlace::EveryScreen => return vec![Text::PlaceEveryScreen],
            CatalogPlace::At(place) => place,
        };
        let screen = Text::DestinationName(place.screen());
        match place {
            GuidePlace::Screen(_) => vec![screen],
            GuidePlace::Stage(stage) => vec![screen, Text::StageName(stage)],
            GuidePlace::Settings(tab) => vec![screen, tab.label()],
            GuidePlace::Library(tab) => vec![screen, Text::DestinationName(tab.place())],
        }
    }

    /// Its name in `texts`' language: "Settings › Keys and plans".
    pub fn name(self, texts: &Catalog) -> String {
        self.name_parts()
            .into_iter()
            .map(|part| texts.get(part).into_owned())
            .collect::<Vec<_>>()
            .join(" › ")
    }

    /// What it needs, written per place.
    pub fn needs(self) -> PlaceNeed {
        let place = match self {
            CatalogPlace::EveryScreen => return PlaceNeed::Nothing,
            CatalogPlace::At(place) => place,
        };
        match place {
            GuidePlace::Screen(screen) => match screen {
                // The open project's places ask for one while none is.
                Destination::Overview
                | Destination::Research
                | Destination::Themes
                | Destination::World
                | Destination::Styles
                | Destination::Narrators
                | Destination::Products
                | Destination::Templates
                | Destination::Channels
                | Destination::Accounts
                | Destination::Performance => PlaceNeed::Project,
                // With *No project* open, Videos lists the loose videos and
                // Highlights its own sources.
                Destination::Videos
                | Destination::Highlights
                | Destination::Library
                | Destination::Jobs
                | Destination::Costs
                | Destination::Guide
                | Destination::Settings => PlaceNeed::Nothing,
            },
            // A loose video has stages too. Brief (an ad's), Highlight (a
            // highlight's) and Capture (a captured narration's) show for some videos only; the window
            // checks that when a pointer opens them, as a tour step does.
            GuidePlace::Stage(_) => PlaceNeed::Video,
            GuidePlace::Settings(tab) => match tab {
                SettingsTab::Project => PlaceNeed::Project,
                SettingsTab::Keys
                | SettingsTab::Work
                | SettingsTab::Language
                | SettingsTab::Networks
                | SettingsTab::Publishing
                | SettingsTab::Appearance
                | SettingsTab::Metrics
                | SettingsTab::Dossier
                | SettingsTab::Checks
                | SettingsTab::MediaBanks
                | SettingsTab::MotionGuides
                | SettingsTab::CustomScenes
                | SettingsTab::ThreeD
                | SettingsTab::Storage
                | SettingsTab::Backup
                | SettingsTab::About => PlaceNeed::Nothing,
            },
            GuidePlace::Library(_) => PlaceNeed::Nothing,
        }
    }

    /// Whether it can be used in `state`, and why not.
    pub fn availability(self, state: PlaceState) -> Result<(), PlaceBlock> {
        match self.needs() {
            PlaceNeed::Nothing => Ok(()),
            PlaceNeed::Project if state.project_open => Ok(()),
            PlaceNeed::Project => Err(PlaceBlock::NoProject),
            PlaceNeed::Video if state.video_open => Ok(()),
            PlaceNeed::Video => Err(PlaceBlock::NoVideo),
        }
    }

    /// The place that holds the same kind of item with no project open:
    /// the global library's tab for a project's World, Styles, Narrators,
    /// Products or Templates.
    pub fn instead(self) -> Option<CatalogPlace> {
        match self {
            CatalogPlace::At(GuidePlace::Screen(screen)) => {
                LibraryTab::of(screen).map(|tab| CatalogPlace::At(GuidePlace::Library(tab)))
            }
            _ => None,
        }
    }

    /// The anchors a pointer can light here: those its tours light, in
    /// the tours' order, then its pointer-only ones.
    pub fn anchors(self) -> Vec<PlaceAnchor> {
        let mut anchors: Vec<PlaceAnchor> = Vec::new();
        for tour in self.tours() {
            for step in tour.steps {
                let Some(anchor) = step.anchor else { continue };
                if anchors.iter().all(|known| known.anchor != anchor) {
                    anchors.push(PlaceAnchor {
                        anchor,
                        name: Text::TourStepTitle(tour.id, step.key),
                    });
                }
            }
        }
        if let CatalogPlace::At(place) = self {
            for (_, control) in POINTER_ONLY.iter().filter(|(at, _)| *at == place) {
                let anchor = TourAnchor::Control(*control);
                if anchors.iter().all(|known| known.anchor != anchor) {
                    anchors.push(PlaceAnchor {
                        anchor,
                        name: Text::PointerAnchorName(*control),
                    });
                }
            }
        }
        anchors
    }

    /// The anchor `code` names here, if it is one of this place's.
    pub fn anchor(self, code: &str) -> Option<PlaceAnchor> {
        self.anchors()
            .into_iter()
            .find(|anchor| anchor.code() == code)
    }

    /// The first tour step here that lights `anchor`, with its tour: what
    /// a pointer's card says and where it falls back to (#419). `None` for
    /// a pointer-only anchor.
    pub fn step_lighting(
        self,
        anchor: TourAnchor,
    ) -> Option<(&'static Tour, &'static crate::TourStep)> {
        self.tours().find_map(|tour| {
            tour.steps
                .iter()
                .find(|step| step.anchor == Some(anchor))
                .map(|step| (tour, step))
        })
    }

    /// The tours whose steps make its anchors: the welcome tour for every
    /// screen; the place's own tours, the editor's aside.
    fn tours(self) -> impl Iterator<Item = &'static Tour> {
        // `None` for no tour at all; `Some(None)` for the welcome tour.
        let wanted: Option<Option<TourPlace>> = match self {
            CatalogPlace::EveryScreen => Some(None),
            CatalogPlace::At(GuidePlace::Stage(Stage::Edit)) => None,
            CatalogPlace::At(place) => Some(Some(place.tour_place())),
        };
        Tour::ALL
            .into_iter()
            .filter(move |tour| wanted == Some(tour.place))
    }
}

impl Control {
    pub const ALL: [Control; 327] = [
        Control::ResearchChannel,
        Control::ResearchFormat,
        Control::ResearchSeeds,
        Control::ResearchRun,
        Control::ThemesPick,
        Control::ThemesSuggest,
        Control::ThemesInLine,
        Control::ThemeIdea,
        Control::ThemeReasons,
        Control::ThemeActions,
        Control::ThemesProjects,
        Control::ProjectSwitcher,
        Control::ProjectNarrator,
        Control::ProjectFormat,
        Control::ProjectMode,
        Control::ProjectSettingsEdit,
        Control::RunAhead,
        Control::DossierStart,
        Control::DossierTabs,
        Control::DossierMarks,
        Control::DossierEntries,
        Control::DossierAdd,
        Control::DossierConfirmAll,
        Control::DossierResearch,
        Control::DossierQuestions,
        Control::DossierRuns,
        Control::DossierReview,
        Control::DossierBible,
        Control::DossierDeclare,
        Control::DossierDeclared,
        Control::DossierOwnFootage,
        Control::DossierCreditsOnScreen,
        Control::DossierMediaTerms,
        Control::DossierBankSearch,
        Control::DossierPool,
        Control::DossierMediaReview,
        Control::SettingsResearchDepth,
        Control::SettingsDossierChannels,
        Control::SettingsDossierSent,
        Control::SettingsIndexLeads,
        Control::SettingsLicences,
        Control::SettingsReviewModel,
        Control::SettingsReuse,
        Control::SettingsExcerpts,
        Control::SettingsVariety,
        Control::SettingsPacing,
        Control::SettingsMediaBanks,
        Control::SettingsBankKey,
        Control::SettingsCustomBanks,
        Control::SettingsBankSent,
        Control::SettingsGuideRust,
        Control::SettingsGuideCpp,
        Control::SettingsGuideDefault,
        Control::SettingsBrowserFound,
        Control::SettingsBrowserTest,
        Control::SettingsBrowserChoice,
        Control::SettingsBlender,
        Control::SettingsBlenderTest,
        Control::SettingsBlenderDevice,
        Control::BriefAngle,
        Control::BriefClaims,
        Control::BriefWords,
        Control::BriefConfirm,
        Control::ScriptBody,
        Control::ScriptReview,
        Control::ScriptActions,
        Control::ScriptEstimate,
        Control::ScriptClaims,
        Control::ScriptDossierCheck,
        Control::ScriptCheck,
        Control::ScriptDetails,
        Control::MusicPrompt,
        Control::ScriptVersions,
        Control::MusicTrack,
        Control::NarrationStatus,
        Control::NarrationGenerate,
        Control::NarrationPlayer,
        Control::NarrationCheck,
        Control::NarrationImport,
        Control::NarrationCapture,
        Control::CaptureSummary,
        Control::CaptureTest,
        Control::CaptureTakes,
        Control::CaptureAnalysis,
        Control::CaptureControl,
        Control::CapturePerformed,
        Control::CaptureRemove,
        Control::ScenesPlan,
        Control::ScenesFilter,
        Control::ScenesViewSwitch,
        Control::WhoAppears,
        Control::ScenesPlace,
        Control::SceneRedraw,
        Control::SceneFound,
        Control::SceneComposed,
        Control::ComposeNow,
        Control::SceneCustom,
        Control::SceneCustomWrite,
        Control::SceneCustomClip,
        Control::ScenesWriteCustom,
        Control::SceneThreeD,
        Control::SceneThreeDClip,
        Control::SceneThreeDDraw,
        Control::SceneThreeDMap,
        Control::SceneThreeDModel,
        Control::SceneThreeDWritten,
        Control::SceneThreeDWrite,
        Control::ScenesWriteThreeD,
        Control::SceneThreeDGround,
        Control::ScenesDrawThreeD,
        Control::PictureCheck,
        Control::ScenePlanCheck,
        Control::ClipCheck,
        Control::SceneChat,
        Control::ShotLook,
        Control::EndCard,
        Control::ProductCheck,
        Control::ClipProductCheck,
        Control::ClipsAnimate,
        Control::ClipMotion,
        Control::ClipModel,
        Control::ClipCost,
        Control::ClipReview,
        Control::ClipFollowOn,
        Control::ClipMotionGuide,
        Control::ClipDrafts,
        Control::PersonaVoice,
        Control::PersonaStyle,
        Control::PersonaPresets,
        Control::PersonaRealistic,
        Control::PersonaShare,
        Control::PersonaLook,
        Control::WorldKinds,
        Control::WorldCharacter,
        Control::WorldPictures,
        Control::WorldPoseSheet,
        Control::WorldActions,
        Control::SourceFile,
        Control::SourceLink,
        Control::SourceCredit,
        Control::SourceActions,
        Control::SourceTabs,
        Control::SourceRead,
        Control::SourcePeople,
        Control::SourceSearch,
        Control::SourceFind,
        Control::SourceHighlights,
        Control::SourceBatch,
        Control::BatchTouches,
        Control::BatchSound,
        Control::BatchLanguages,
        Control::BatchParts,
        Control::SourceResults,
        Control::SourcePosting,
        Control::SourceMark,
        Control::HighlightCut,
        Control::HighlightVideo,
        Control::HighlightCredit,
        Control::HighlightPlaces,
        Control::HighlightSound,
        Control::HighlightLanguages,
        Control::HighlightParts,
        Control::ProductBrief,
        Control::ProductFacts,
        Control::ProductOwnership,
        Control::ProductPictures,
        Control::ProductCutOut,
        Control::ProductLogo,
        Control::ProductActions,
        Control::ProductSheet,
        Control::ProductResearch,
        Control::ProductClaims,
        Control::ProductAngles,
        Control::ProductAngleReview,
        Control::ProductAngleActions,
        Control::StylesParts,
        Control::StyleSections,
        Control::StyleRenderLine,
        Control::StyleActions,
        Control::StyleMenu,
        Control::StyleReferenceVideos,
        Control::LibrarySharing,
        Control::TemplateVersions,
        Control::TemplateSource,
        Control::TemplateFields,
        Control::TemplateVariables,
        Control::TemplateActions,
        Control::EditorPreview,
        Control::EditorTouches,
        Control::EditorTracks,
        Control::EditorTools,
        Control::EditorTransitions,
        Control::EditorSnap,
        Control::EditorUndo,
        Control::EditorMix,
        Control::EditorCaptions,
        Control::EditorAspect,
        Control::EditorFinish,
        Control::EditorFraming,
        Control::EditorMotion,
        Control::EditorPerformed,
        Control::EditorSuggestions,
        Control::EditorRetention,
        Control::EditorPacing,
        Control::EditorFootage,
        Control::EditorExcerpts,
        Control::EditorRender,
        Control::RenderVideo,
        Control::RenderChecks,
        Control::RenderSettings,
        Control::RenderLast,
        Control::ChannelNiche,
        Control::ChannelLook,
        Control::ChannelMarket,
        Control::ChannelPersona,
        Control::ChannelFormat,
        Control::ChannelDefaults,
        Control::ChannelGraphics,
        Control::AccountCard,
        Control::AccountEdit,
        Control::AccountPreset,
        Control::AccountConnection,
        Control::AccountAdd,
        Control::CredentialsWhy,
        Control::CredentialsCard,
        Control::CredentialsSetup,
        Control::CredentialsAudits,
        Control::CredentialsState,
        Control::PublishVideo,
        Control::PublishMetadata,
        Control::PublishTextsCheck,
        Control::PublishDisclosure,
        Control::PublishCredits,
        Control::PublishThumbnail,
        Control::PublishChapters,
        Control::PublishUpload,
        Control::UploadWhen,
        Control::PublishPost,
        Control::MissedList,
        Control::MissedSend,
        Control::MissedNewTime,
        Control::MissedCancel,
        Control::MissedLater,
        Control::PerformanceDrops,
        Control::CostsMonth,
        Control::CostsBudgets,
        Control::CostsRates,
        Control::CostsChannels,
        Control::CostsVideos,
        Control::CostsProjects,
        Control::JobsPanel,
        Control::JobsFilter,
        Control::OpenProject,
        Control::SearchField,
        Control::LooseNew,
        Control::LooseNewAd,
        Control::VideoList,
        Control::NewVideo,
        Control::ListedVideos,
        Control::OwnIdea,
        Control::OverviewFirstSteps,
        Control::OverviewVideos,
        Control::OverviewNextStep,
        Control::OverviewVariety,
        Control::OverviewIdeas,
        Control::OverviewProject,
        Control::LibraryTabs,
        Control::JobProgress,
        Control::JobCancel,
        Control::JobRetry,
        Control::DecisionEngine,
        Control::AnalysisLimit,
        Control::KeysKept,
        Control::KeyCard,
        Control::KeySetup,
        Control::KeyTest,
        Control::PlanCard,
        Control::ClaudePlanCard,
        Control::GooglePlanCard,
        Control::GoogleRoute,
        Control::ClaudeRoute,
        Control::ChatGptPlanCard,
        Control::OpenAiRoute,
        Control::TextProvider,
        Control::AiChecks,
        Control::SceneWriting,
        Control::PictureCheckModel,
        Control::ResearchProvider,
        Control::PictureModel,
        Control::ModelsPerVideo,
        Control::TranscriptionProvider,
        Control::NarrationModel,
        Control::VideoAnalysisProvider,
        Control::AppearanceStyle,
        Control::AppearanceScenesView,
        Control::AppearanceTheme,
        Control::AppearanceFollow,
        Control::AppearanceAccent,
        Control::AppearanceDensity,
        Control::AppearanceSize,
        Control::AppearanceSidebar,
        Control::AppearanceStartScreen,
        Control::AppearanceButton,
        Control::AppearanceLanguage,
        Control::AppearanceTours,
        Control::AppearanceChatPlacement,
        Control::AppearanceHelpModel,
        Control::MetricsSync,
        Control::AgentSwitch,
        Control::AgentStatus,
        Control::AboutVersion,
        Control::AboutUpdates,
        Control::AboutFfmpeg,
        Control::AboutNotices,
        Control::AboutDiagnostics,
        Control::AboutPrivacy,
        Control::BackupCreate,
        Control::BackupAutomatic,
        Control::BackupRestore,
        Control::BackupSettingsFile,
        Control::StorageBaseFolder,
        Control::StorageChange,
        Control::StorageMove,
        Control::ProjectKeysKept,
        Control::ProjectKeyCard,
        Control::ProjectKeyBudget,
        Control::NewProduct,
    ];

    /// Its code in pointers (`bardo:show/products#new-product`): stable,
    /// lowercase, with no `/` or `#`. Never change one a guide page or a
    /// saved answer may hold.
    pub fn code(self) -> &'static str {
        match self {
            Control::ResearchChannel => "research-channel",
            Control::ResearchFormat => "research-format",
            Control::ResearchSeeds => "research-seeds",
            Control::ResearchRun => "research-run",
            Control::ThemesPick => "themes-pick",
            Control::ThemesSuggest => "themes-suggest",
            Control::ThemesInLine => "themes-in-line",
            Control::ThemeIdea => "theme-idea",
            Control::ThemeReasons => "theme-reasons",
            Control::ThemeActions => "theme-actions",
            Control::ThemesProjects => "themes-projects",
            Control::ProjectSwitcher => "video-switcher",
            Control::ProjectNarrator => "video-narrator",
            Control::ProjectFormat => "video-format",
            Control::ProjectMode => "video-mode",
            Control::ProjectSettingsEdit => "video-settings",
            Control::RunAhead => "run-ahead",
            Control::DossierStart => "dossier-start",
            Control::DossierTabs => "dossier-tabs",
            Control::DossierMarks => "dossier-marks",
            Control::DossierEntries => "dossier-entries",
            Control::DossierAdd => "dossier-add",
            Control::DossierConfirmAll => "dossier-confirm-all",
            Control::DossierResearch => "dossier-research",
            Control::DossierQuestions => "dossier-questions",
            Control::DossierRuns => "dossier-runs",
            Control::DossierReview => "dossier-check",
            Control::DossierBible => "dossier-bible",
            Control::DossierDeclare => "dossier-declare",
            Control::DossierDeclared => "dossier-declared",
            Control::DossierOwnFootage => "dossier-own-footage",
            Control::DossierCreditsOnScreen => "dossier-credits-on-screen",
            Control::DossierMediaTerms => "dossier-media-terms",
            Control::DossierBankSearch => "dossier-bank-search",
            Control::DossierPool => "dossier-pool",
            Control::DossierMediaReview => "dossier-media-review",
            Control::SettingsResearchDepth => "settings-research-depth",
            Control::SettingsDossierChannels => "settings-dossier-channels",
            Control::SettingsDossierSent => "settings-dossier-sent",
            Control::SettingsIndexLeads => "settings-index-leads",
            Control::SettingsLicences => "settings-licences",
            Control::SettingsReviewModel => "settings-review-model",
            Control::SettingsReuse => "settings-reuse",
            Control::SettingsVariety => "settings-variety",
            Control::SettingsPacing => "settings-pacing",
            Control::SettingsExcerpts => "settings-excerpts",
            Control::SettingsMediaBanks => "settings-media-banks",
            Control::SettingsBankKey => "settings-bank-key",
            Control::SettingsCustomBanks => "settings-custom-banks",
            Control::SettingsBankSent => "settings-bank-sent",
            Control::SettingsGuideRust => "settings-guide-rust",
            Control::SettingsGuideCpp => "settings-guide-cpp",
            Control::SettingsGuideDefault => "settings-guide-default",
            Control::SettingsBrowserFound => "settings-browser-found",
            Control::SettingsBrowserTest => "settings-browser-test",
            Control::SettingsBrowserChoice => "settings-browser-choice",
            Control::SettingsBlender => "settings-blender",
            Control::SettingsBlenderTest => "settings-blender-test",
            Control::SettingsBlenderDevice => "settings-blender-device",
            Control::BriefAngle => "brief-angle",
            Control::BriefClaims => "brief-claims",
            Control::BriefWords => "brief-words",
            Control::BriefConfirm => "brief-confirm",
            Control::ScriptBody => "script-body",
            Control::ScriptReview => "script-review",
            Control::ScriptActions => "script-actions",
            Control::ScriptEstimate => "script-estimate",
            Control::ScriptClaims => "script-claims",
            Control::ScriptDossierCheck => "script-dossier-check",
            Control::ScriptCheck => "script-check",
            Control::ScriptDetails => "script-details",
            Control::MusicPrompt => "music-prompt",
            Control::ScriptVersions => "script-versions",
            Control::MusicTrack => "music-track",
            Control::NarrationStatus => "narration-status",
            Control::NarrationGenerate => "narration-generate",
            Control::NarrationPlayer => "narration-player",
            Control::NarrationCheck => "narration-check",
            Control::NarrationImport => "narration-import",
            Control::NarrationCapture => "narration-capture",
            Control::CaptureSummary => "capture-summary",
            Control::CaptureTest => "capture-test",
            Control::CaptureTakes => "capture-takes",
            Control::CaptureAnalysis => "capture-analysis",
            Control::CaptureControl => "capture-control",
            Control::CapturePerformed => "capture-performed",
            Control::CaptureRemove => "capture-remove",
            Control::ScenesPlan => "scenes-plan",
            Control::ScenesFilter => "scenes-filter",
            Control::ScenesViewSwitch => "scenes-view",
            Control::WhoAppears => "who-appears",
            Control::ScenesPlace => "scenes-place",
            Control::SceneRedraw => "scene-redraw",
            Control::SceneFound => "scene-found",
            Control::SceneComposed => "scene-composed",
            Control::ComposeNow => "compose-now",
            Control::SceneCustom => "scene-custom",
            Control::SceneCustomWrite => "scene-custom-write",
            Control::SceneCustomClip => "scene-custom-clip",
            Control::ScenesWriteCustom => "scenes-write-custom",
            Control::SceneThreeD => "scene-three-d",
            Control::SceneThreeDClip => "scene-three-d-clip",
            Control::SceneThreeDDraw => "scene-three-d-draw",
            Control::SceneThreeDMap => "scene-three-d-map",
            Control::SceneThreeDModel => "scene-three-d-model",
            Control::SceneThreeDWritten => "scene-three-d-written",
            Control::SceneThreeDWrite => "scene-three-d-write",
            Control::ScenesWriteThreeD => "scenes-write-three-d",
            Control::SceneThreeDGround => "scene-three-d-ground",
            Control::ScenesDrawThreeD => "scenes-draw-three-d",
            Control::PictureCheck => "picture-check",
            Control::ScenePlanCheck => "scene-plan-check",
            Control::ClipCheck => "clip-check",
            Control::SceneChat => "scene-chat",
            Control::ShotLook => "shot-look",
            Control::EndCard => "end-card",
            Control::ProductCheck => "product-check",
            Control::ClipProductCheck => "clip-product-check",
            Control::ClipsAnimate => "clips-animate",
            Control::ClipMotion => "clip-motion",
            Control::ClipModel => "clip-model",
            Control::ClipCost => "clip-cost",
            Control::ClipReview => "clip-review",
            Control::ClipFollowOn => "clip-follow-on",
            Control::ClipMotionGuide => "clip-motion-guide",
            Control::ClipDrafts => "clip-drafts",
            Control::PersonaVoice => "persona-voice",
            Control::PersonaStyle => "persona-style",
            Control::PersonaPresets => "persona-presets",
            Control::PersonaRealistic => "persona-realistic",
            Control::PersonaShare => "persona-share",
            Control::PersonaLook => "persona-look",
            Control::WorldKinds => "world-kinds",
            Control::WorldCharacter => "world-character",
            Control::WorldPictures => "world-pictures",
            Control::WorldPoseSheet => "world-pose-sheet",
            Control::WorldActions => "world-actions",
            Control::SourceFile => "source-file",
            Control::SourceLink => "source-link",
            Control::SourceCredit => "source-credit",
            Control::SourceActions => "source-actions",
            Control::SourceTabs => "source-tabs",
            Control::SourceRead => "source-read",
            Control::SourcePeople => "source-people",
            Control::SourceSearch => "source-search",
            Control::SourceFind => "source-find",
            Control::SourceHighlights => "source-highlights",
            Control::SourceBatch => "source-batch",
            Control::BatchTouches => "batch-touches",
            Control::BatchSound => "batch-sound",
            Control::BatchLanguages => "batch-languages",
            Control::BatchParts => "batch-parts",
            Control::SourceResults => "source-results",
            Control::SourcePosting => "source-posting",
            Control::SourceMark => "source-mark",
            Control::HighlightCut => "highlight-cut",
            Control::HighlightVideo => "highlight-video",
            Control::HighlightCredit => "highlight-credit",
            Control::HighlightPlaces => "highlight-places",
            Control::HighlightSound => "highlight-sound",
            Control::HighlightLanguages => "highlight-languages",
            Control::HighlightParts => "highlight-parts",
            Control::ProductBrief => "product-brief",
            Control::ProductFacts => "product-facts",
            Control::ProductOwnership => "product-ownership",
            Control::ProductPictures => "product-pictures",
            Control::ProductCutOut => "product-cut-out",
            Control::ProductLogo => "product-logo",
            Control::ProductActions => "product-actions",
            Control::ProductSheet => "product-sheet",
            Control::ProductResearch => "product-research",
            Control::ProductClaims => "product-claims",
            Control::ProductAngles => "product-angles",
            Control::ProductAngleReview => "product-angle-review",
            Control::ProductAngleActions => "product-angle-actions",
            Control::StylesParts => "styles-parts",
            Control::StyleSections => "style-sections",
            Control::StyleRenderLine => "style-render-line",
            Control::StyleActions => "style-actions",
            Control::StyleMenu => "style-menu",
            Control::StyleReferenceVideos => "style-reference-videos",
            Control::LibrarySharing => "library-sharing",
            Control::TemplateVersions => "template-versions",
            Control::TemplateSource => "template-source",
            Control::TemplateFields => "template-fields",
            Control::TemplateVariables => "template-variables",
            Control::TemplateActions => "template-actions",
            Control::EditorPreview => "editor-preview",
            Control::EditorTouches => "editor-touches",
            Control::EditorTracks => "editor-tracks",
            Control::EditorTools => "editor-tools",
            Control::EditorTransitions => "editor-transitions",
            Control::EditorSnap => "editor-snap",
            Control::EditorUndo => "editor-undo",
            Control::EditorMix => "editor-mix",
            Control::EditorCaptions => "editor-captions",
            Control::EditorAspect => "editor-aspect",
            Control::EditorFinish => "editor-finish",
            Control::EditorFraming => "editor-framing",
            Control::EditorMotion => "editor-motion",
            Control::EditorPerformed => "editor-performed",
            Control::EditorSuggestions => "editor-suggestions",
            Control::EditorRetention => "editor-retention",
            Control::EditorPacing => "editor-pacing",
            Control::EditorFootage => "editor-footage",
            Control::EditorExcerpts => "editor-excerpts",
            Control::EditorRender => "editor-render",
            Control::RenderVideo => "render-video",
            Control::RenderChecks => "render-checks",
            Control::RenderSettings => "render-settings",
            Control::RenderLast => "render-last",
            Control::ChannelNiche => "channel-niche",
            Control::ChannelLook => "channel-look",
            Control::ChannelMarket => "channel-market",
            Control::ChannelPersona => "channel-persona",
            Control::ChannelFormat => "channel-format",
            Control::ChannelDefaults => "channel-defaults",
            Control::ChannelGraphics => "channel-graphics",
            Control::AccountCard => "account-card",
            Control::AccountEdit => "account-edit",
            Control::AccountPreset => "account-preset",
            Control::AccountConnection => "account-connection",
            Control::AccountAdd => "account-add",
            Control::CredentialsWhy => "credentials-why",
            Control::CredentialsCard => "credentials-card",
            Control::CredentialsSetup => "credentials-setup",
            Control::CredentialsAudits => "credentials-audits",
            Control::CredentialsState => "credentials-state",
            Control::PublishVideo => "publish-video",
            Control::PublishMetadata => "publish-metadata",
            Control::PublishTextsCheck => "publish-texts-check",
            Control::PublishDisclosure => "publish-disclosure",
            Control::PublishCredits => "publish-credits",
            Control::PublishThumbnail => "publish-thumbnail",
            Control::PublishChapters => "publish-chapters",
            Control::PublishUpload => "publish-upload",
            Control::UploadWhen => "upload-when",
            Control::PublishPost => "publish-post",
            Control::MissedList => "missed-list",
            Control::MissedSend => "missed-send",
            Control::MissedNewTime => "missed-new-time",
            Control::MissedCancel => "missed-cancel",
            Control::MissedLater => "missed-later",
            Control::PerformanceDrops => "performance-drops",
            Control::CostsMonth => "costs-month",
            Control::CostsBudgets => "costs-budgets",
            Control::CostsRates => "costs-rates",
            Control::CostsChannels => "costs-channels",
            Control::CostsVideos => "costs-videos",
            Control::CostsProjects => "costs-projects",
            Control::JobsPanel => "jobs-panel",
            Control::JobsFilter => "jobs-filter",
            Control::OpenProject => "open-project",
            Control::SearchField => "search-field",
            Control::LooseNew => "loose-new",
            Control::LooseNewAd => "loose-new-ad",
            Control::VideoList => "video-list",
            Control::NewVideo => "new-video",
            Control::ListedVideos => "listed-videos",
            Control::OwnIdea => "own-idea",
            Control::OverviewFirstSteps => "overview-first-steps",
            Control::OverviewVideos => "overview-videos",
            Control::OverviewNextStep => "overview-next-step",
            Control::OverviewVariety => "overview-variety",
            Control::OverviewIdeas => "overview-ideas",
            Control::OverviewProject => "overview-project",
            Control::LibraryTabs => "library-tabs",
            Control::JobProgress => "job-progress",
            Control::JobCancel => "job-cancel",
            Control::JobRetry => "job-retry",
            Control::DecisionEngine => "decision-engine",
            Control::AnalysisLimit => "analysis-limit",
            Control::KeysKept => "keys-kept",
            Control::KeyCard => "key-card",
            Control::KeySetup => "key-setup",
            Control::KeyTest => "key-test",
            Control::PlanCard => "plan-card",
            Control::ClaudePlanCard => "claude-plan-card",
            Control::GooglePlanCard => "google-plan-card",
            Control::ClaudeRoute => "claude-route",
            Control::GoogleRoute => "google-route",
            Control::ChatGptPlanCard => "chatgpt-plan-card",
            Control::OpenAiRoute => "openai-route",
            Control::TextProvider => "text-provider",
            Control::AiChecks => "ai-checks",
            Control::SceneWriting => "scene-writing",
            Control::PictureCheckModel => "picture-check-model",
            Control::ResearchProvider => "research-provider",
            Control::PictureModel => "picture-model",
            Control::ModelsPerVideo => "models-per-video",
            Control::TranscriptionProvider => "transcription-provider",
            Control::NarrationModel => "narration-model",
            Control::VideoAnalysisProvider => "video-analysis-provider",
            Control::AppearanceStyle => "appearance-interface-style",
            Control::AppearanceScenesView => "appearance-scenes-view",
            Control::AppearanceTheme => "appearance-theme",
            Control::AppearanceFollow => "appearance-follow",
            Control::AppearanceAccent => "appearance-accent",
            Control::AppearanceDensity => "appearance-density",
            Control::AppearanceSize => "appearance-size",
            Control::AppearanceSidebar => "appearance-sidebar",
            Control::AppearanceStartScreen => "appearance-start-screen",
            Control::AppearanceButton => "appearance-button",
            Control::AppearanceLanguage => "appearance-language",
            Control::AppearanceTours => "appearance-tours",
            Control::AppearanceChatPlacement => "appearance-chat-placement",
            Control::AppearanceHelpModel => "appearance-help-model",
            Control::MetricsSync => "metrics-sync",
            Control::AgentSwitch => "agent-switch",
            Control::AgentStatus => "agent-status",
            Control::AboutVersion => "about-version",
            Control::AboutUpdates => "about-updates",
            Control::AboutFfmpeg => "about-ffmpeg",
            Control::AboutNotices => "about-notices",
            Control::AboutDiagnostics => "about-diagnostics",
            Control::AboutPrivacy => "about-privacy",
            Control::BackupCreate => "backup-create",
            Control::BackupAutomatic => "backup-automatic",
            Control::BackupRestore => "backup-restore",
            Control::BackupSettingsFile => "backup-settings-file",
            Control::StorageBaseFolder => "storage-base-folder",
            Control::StorageChange => "storage-change",
            Control::StorageMove => "storage-move",
            Control::ProjectKeysKept => "project-keys-kept",
            Control::ProjectKeyCard => "project-key-card",
            Control::ProjectKeyBudget => "project-key-budget",
            Control::NewProduct => "new-product",
        }
    }
}

impl TourAnchor {
    /// Every anchor: the navigation's sections and places, the parts the
    /// arrangements tag, and every control.
    pub fn all() -> Vec<TourAnchor> {
        let groups = NavSection::ALL.into_iter().map(TourAnchor::NavGroup);
        let places = Destination::ALL.into_iter().map(TourAnchor::NavPlace);
        let parts = [
            TourAnchor::Header,
            TourAnchor::Stages,
            TourAnchor::Toolbar,
            TourAnchor::Collection,
            TourAnchor::Inspector,
            TourAnchor::Content,
            TourAnchor::Summary,
            TourAnchor::Help,
        ];
        let controls = Control::ALL.into_iter().map(TourAnchor::Control);
        groups.chain(places).chain(parts).chain(controls).collect()
    }

    /// Its code in pointers: `toolbar`, `inspector`, `nav-costs`,
    /// `nav-section-library`, `open-project`, `new-product`. Stable,
    /// lowercase, with no `/` or `#`.
    pub fn code(self) -> String {
        match self {
            TourAnchor::NavGroup(section) => format!(
                "nav-section-{}",
                match section {
                    NavSection::Project => "project",
                    NavSection::Library => "library",
                }
            ),
            TourAnchor::NavPlace(place) => format!("nav-{}", place.code()),
            TourAnchor::Header => "header".to_owned(),
            TourAnchor::Stages => "stages".to_owned(),
            TourAnchor::Toolbar => "toolbar".to_owned(),
            TourAnchor::Collection => "collection".to_owned(),
            TourAnchor::Inspector => "inspector".to_owned(),
            TourAnchor::Content => "content".to_owned(),
            TourAnchor::Summary => "summary".to_owned(),
            TourAnchor::Help => "help".to_owned(),
            TourAnchor::Control(control) => control.code().to_owned(),
        }
    }

    /// The anchor `code` names.
    pub fn from_code(code: &str) -> Option<TourAnchor> {
        Self::all().into_iter().find(|anchor| anchor.code() == code)
    }
}

impl Bardo {
    /// What a place's needs are checked against now. Only the window knows
    /// whether a video is open.
    pub fn place_state(&self, video_open: bool) -> Result<PlaceState, AppError> {
        Ok(PlaceState {
            project_open: self.open_project()?.is_some(),
            video_open,
        })
    }

    /// `place`'s name in the interface language.
    pub fn place_name(&self, place: CatalogPlace) -> String {
        place.name(&self.catalog)
    }
}

#[cfg(test)]
mod tests {
    use bardo_domain::UiLanguage;

    use super::*;

    const NOTHING_OPEN: PlaceState = PlaceState {
        project_open: false,
        video_open: false,
    };

    fn place(code: &str) -> CatalogPlace {
        CatalogPlace::parse(code).unwrap_or_else(|| panic!("no place {code}"))
    }

    fn codes(place: CatalogPlace) -> Vec<String> {
        place.anchors().iter().map(PlaceAnchor::code).collect()
    }

    #[test]
    fn every_place_has_a_code_that_reads_back_and_a_name_in_every_language() {
        let all = CatalogPlace::all();
        assert_eq!(all[0], CatalogPlace::EveryScreen);
        assert_eq!(all.len(), GuidePlace::all().len() + 1);
        for place in &all {
            let code = place.code();
            assert_eq!(CatalogPlace::parse(&code), Some(*place), "{code}");
            assert_eq!(
                all.iter().filter(|other| other.code() == code).count(),
                1,
                "{code} is used twice"
            );
            for language in UiLanguage::ALL {
                let texts = Catalog::load(language);
                for part in place.name_parts() {
                    assert!(texts.has(part), "{language} has no name for {code}");
                }
                assert!(!place.name(&texts).is_empty());
            }
        }
        assert_eq!(CatalogPlace::parse("nowhere"), None);
        // Older names land where guide links' do.
        assert_eq!(place("projects/script"), place("videos/script"));
    }

    #[test]
    fn names_are_the_navigations() {
        let en = Catalog::load(UiLanguage::EnUs);
        let pt = Catalog::load(UiLanguage::PtBr);
        assert_eq!(
            place("settings/keys").name(&en),
            "Settings › Keys and plans"
        );
        assert_eq!(place("videos/script").name(&en), "Videos › Script");
        assert_eq!(
            place("library/products").name(&en),
            "Global library › Products"
        );
        assert_eq!(place("products").name(&en), "Products");
        assert_eq!(place("app").name(&en), "Every screen");
        assert_eq!(place("app").name(&pt), "Todas as telas");
        assert_eq!(
            place("library/products").name(&pt),
            "Biblioteca global › Produtos"
        );
    }

    #[test]
    fn needs_are_written_per_place_not_by_the_navigations_groups() {
        // A Settings tab can need a project, and the videos of no project
        // need none.
        assert_eq!(place("settings/project").needs(), PlaceNeed::Project);
        assert_eq!(place("settings/keys").needs(), PlaceNeed::Nothing);
        assert_eq!(place("videos").needs(), PlaceNeed::Nothing);
        assert_eq!(place("products").needs(), PlaceNeed::Project);
        assert_eq!(place("overview").needs(), PlaceNeed::Project);
        assert_eq!(place("library/products").needs(), PlaceNeed::Nothing);
        assert_eq!(place("costs").needs(), PlaceNeed::Nothing);
        assert_eq!(place("app").needs(), PlaceNeed::Nothing);
        for stage in Stage::ALL {
            assert_eq!(
                CatalogPlace::At(GuidePlace::Stage(stage)).needs(),
                PlaceNeed::Video
            );
        }
    }

    #[test]
    fn every_places_need_is_the_written_one() {
        use PlaceNeed::{Nothing, Project, Video};
        let expected = [
            ("app", Nothing),
            ("overview", Project),
            ("research", Project),
            ("themes", Project),
            ("videos", Nothing),
            ("highlights", Nothing),
            ("world", Project),
            ("styles", Project),
            ("narrators", Project),
            ("products", Project),
            ("templates", Project),
            ("channels", Project),
            ("accounts", Project),
            ("performance", Project),
            ("library", Nothing),
            ("jobs", Nothing),
            ("costs", Nothing),
            ("settings", Nothing),
            ("videos/dossier", Video),
            ("videos/highlight", Video),
            ("videos/brief", Video),
            ("videos/script", Video),
            ("videos/narration", Video),
            ("videos/capture", Video),
            ("videos/scenes", Video),
            ("videos/clips", Video),
            ("videos/edit", Video),
            ("videos/render", Video),
            ("videos/publish", Video),
            ("settings/appearance", Nothing),
            ("settings/language", Nothing),
            ("settings/storage", Nothing),
            ("settings/backup", Nothing),
            ("settings/about", Nothing),
            ("settings/keys", Nothing),
            ("settings/work", Nothing),
            ("settings/checks", Nothing),
            ("settings/dossier", Nothing),
            ("settings/media-banks", Nothing),
            ("settings/motion-guides", Nothing),
            ("settings/custom-scenes", Nothing),
            ("settings/3d-scenes", Nothing),
            ("settings/networks", Nothing),
            ("settings/publishing", Nothing),
            ("settings/metrics", Nothing),
            ("settings/project", Project),
            ("library/world", Nothing),
            ("library/styles", Nothing),
            ("library/narrators", Nothing),
            ("library/products", Nothing),
            ("library/templates", Nothing),
        ];
        let all: Vec<String> = CatalogPlace::all()
            .into_iter()
            .map(CatalogPlace::code)
            .collect();
        let listed: Vec<String> = expected
            .iter()
            .map(|(code, _)| (*code).to_owned())
            .collect();
        assert_eq!(all, listed, "every place, in order");
        for (code, need) in expected {
            assert_eq!(place(code).needs(), need, "{code}");
        }
        // The Guide screen is no place a pointer opens.
        assert_eq!(CatalogPlace::parse("guide"), None);
    }

    #[test]
    fn anchor_codes_stay_as_written() {
        for (anchor, code) in [
            (TourAnchor::NavPlace(Destination::Costs), "nav-costs"),
            (TourAnchor::NavPlace(Destination::Videos), "nav-videos"),
            (
                TourAnchor::NavGroup(NavSection::Project),
                "nav-section-project",
            ),
            (TourAnchor::Toolbar, "toolbar"),
            (TourAnchor::Inspector, "inspector"),
            (TourAnchor::Control(Control::NewProduct), "new-product"),
            (TourAnchor::Control(Control::ProductBrief), "product-brief"),
        ] {
            assert_eq!(anchor.code(), code);
        }
    }

    #[test]
    fn every_place_says_whether_it_can_be_used_and_why_not() {
        let open = PlaceState {
            project_open: true,
            video_open: true,
        };
        for place in CatalogPlace::all() {
            assert_eq!(place.availability(open), Ok(()), "{}", place.code());
            let blocked = place.availability(NOTHING_OPEN);
            match place.needs() {
                PlaceNeed::Nothing => assert_eq!(blocked, Ok(())),
                PlaceNeed::Project => assert_eq!(blocked, Err(PlaceBlock::NoProject)),
                PlaceNeed::Video => assert_eq!(blocked, Err(PlaceBlock::NoVideo)),
            }
        }
        // A loose video: its stages, with no project.
        let loose = PlaceState {
            project_open: false,
            video_open: true,
        };
        assert_eq!(place("videos/script").availability(loose), Ok(()));
        assert_eq!(
            place("overview").availability(loose),
            Err(PlaceBlock::NoProject)
        );
    }

    #[test]
    fn with_no_project_open_products_says_why_and_the_global_library_can() {
        let products = place("products");
        let block = products.availability(NOTHING_OPEN).unwrap_err();
        assert_eq!(block, PlaceBlock::NoProject);
        assert_eq!(block.message(), Text::PlaceNeedsProject);
        let instead = products.instead().expect("a global place instead");
        assert_eq!(instead, place("library/products"));
        assert_eq!(instead.availability(NOTHING_OPEN), Ok(()));
        // New product is at both.
        assert!(products.anchor("new-product").is_some());
        assert!(instead.anchor("new-product").is_some());
        // And the switcher that opens a project is on every screen.
        assert!(place("app").anchor("open-project").is_some());
        assert_eq!(place("videos").instead(), None);
    }

    #[test]
    fn block_messages_exist_in_every_language() {
        for language in UiLanguage::ALL {
            let texts = Catalog::load(language);
            for block in [PlaceBlock::NoProject, PlaceBlock::NoVideo] {
                assert!(texts.has(block.message()), "{language} {block:?}");
            }
        }
    }

    #[test]
    fn every_anchor_code_is_unique_reads_back_and_has_no_slash_or_hash() {
        let all = TourAnchor::all();
        let mut seen = std::collections::HashSet::new();
        for anchor in &all {
            let code = anchor.code();
            assert!(seen.insert(code.clone()), "{code} is used twice");
            assert!(
                !code.is_empty()
                    && code
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
                "{code}"
            );
            assert_eq!(TourAnchor::from_code(&code), Some(*anchor), "{code}");
        }
        assert_eq!(TourAnchor::from_code("nowhere"), None);
    }

    #[test]
    fn control_all_lists_every_control() {
        // The enum's variants, read from its source: a control left out of
        // `ALL` would have no code a pointer can name.
        let source = include_str!("tours.rs");
        let start = source.find("pub enum Control {").expect("the enum");
        let body = &source[start..];
        let body = &body[..body.find("\n}").expect("its end")];
        let variants = body
            .lines()
            .skip(1)
            .map(str::trim)
            .filter(|line| {
                line.strip_suffix(',').is_some_and(|name| {
                    name.starts_with(|c: char| c.is_ascii_uppercase())
                        && name.chars().all(|c| c.is_ascii_alphanumeric())
                })
            })
            .count();
        assert_eq!(Control::ALL.len(), variants);
        let unique: std::collections::HashSet<_> = Control::ALL.iter().collect();
        assert_eq!(unique.len(), Control::ALL.len());
    }

    #[test]
    fn the_two_switchers_cannot_be_confused() {
        let title_bar = TourAnchor::Control(Control::OpenProject).code();
        let video = TourAnchor::Control(Control::ProjectSwitcher).code();
        assert_eq!(title_bar, "open-project");
        assert_eq!(video, "video-switcher");
        assert!(!title_bar.contains("video") && !video.contains("project"));
        assert_eq!(
            TourAnchor::NavGroup(NavSection::Library).code(),
            "nav-section-library"
        );
        assert_eq!(
            TourAnchor::NavPlace(Destination::Library).code(),
            "nav-library"
        );
    }

    #[test]
    fn a_places_anchors_are_its_tours_named_by_the_first_step_that_lights_them() {
        let videos = place("videos");
        let switcher = videos.anchor("video-switcher").expect("the video switcher");
        assert_eq!(
            switcher.name,
            Text::TourStepTitle(bardo_domain::TourId::Projects, "switcher")
        );
        // The Scenes tour lights the plan button twice: named by the first.
        let plan = place("videos/scenes").anchor("scenes-plan").expect("plan");
        assert_eq!(
            plan.name,
            Text::TourStepTitle(bardo_domain::TourId::Scenes, "plan")
        );
        // Every tour step's anchor of a place's tours is there, once.
        for place in CatalogPlace::all() {
            let codes = codes(place);
            let unique: std::collections::HashSet<_> = codes.iter().collect();
            assert_eq!(unique.len(), codes.len(), "{}", place.code());
        }
        // A fallback part alone is no anchor of the place.
        assert!(place("products").anchor("inspector").is_none());
        // Products' three tours.
        let products = codes(place("products"));
        assert!(products.contains(&"product-brief".to_owned()));
        assert!(products.contains(&"product-claims".to_owned()));
        assert!(products.contains(&"product-angles".to_owned()));
        assert_eq!(products.last().map(String::as_str), Some("new-product"));
    }

    #[test]
    fn the_welcome_tours_anchors_belong_to_every_screen() {
        let every = codes(place("app"));
        assert_eq!(
            every,
            [
                "open-project",
                "search-field",
                "nav-section-project",
                "nav-section-library",
                "nav-settings",
                "nav-jobs",
                "nav-costs",
                "nav-guide",
                "help",
            ]
        );
    }

    #[test]
    fn the_editors_anchors_are_left_out() {
        assert!(place("videos/edit").anchors().is_empty());
        for place in CatalogPlace::all() {
            for anchor in place.anchors() {
                if let TourAnchor::Control(control) = anchor.anchor {
                    assert!(
                        !format!("{control:?}").starts_with("Editor"),
                        "{} lights {control:?}",
                        place.code()
                    );
                }
            }
        }
    }

    #[test]
    fn every_anchor_a_place_tour_lights_belongs_to_a_place() {
        // The missed posts list is no place, and the editor's are left out.
        for tour in Tour::ALL {
            if tour.over_missed_posts() || tour.place == Some(TourPlace::Stage(Stage::Edit)) {
                continue;
            }
            for step in tour.steps {
                let Some(anchor) = step.anchor else { continue };
                assert!(
                    CatalogPlace::all()
                        .into_iter()
                        .any(|place| place.anchor(&anchor.code()).is_some()),
                    "{:?} step {} lights {anchor:?}, in no place",
                    tour.id,
                    step.key
                );
            }
        }
    }

    #[test]
    fn pointer_only_anchors_are_lit_by_no_tour_step() {
        for (at, control) in POINTER_ONLY {
            let anchor = TourAnchor::Control(*control);
            assert!(
                Tour::ALL
                    .into_iter()
                    .flat_map(|tour| tour.steps)
                    .all(|step| step.anchor != Some(anchor)),
                "{control:?} has a tour step: it is no pointer-only anchor"
            );
            let found = CatalogPlace::At(*at)
                .anchor(control.code())
                .expect("listed at its place");
            assert_eq!(found.name, Text::PointerAnchorName(*control));
        }
    }

    /// An answer about drafts has *Make the final* to point at (#604).
    #[test]
    fn clips_offers_the_buttons_of_a_draft() {
        let clips = CatalogPlace::At(GuidePlace::Stage(Stage::Clips));
        let drafts = clips.anchor("clip-drafts").map(|found| found.anchor);
        assert_eq!(drafts, Some(TourAnchor::Control(Control::ClipDrafts)));
    }
}
