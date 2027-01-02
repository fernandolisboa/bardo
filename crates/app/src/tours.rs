//! Guided tours (issue #105): the window dims, one component at a time
//! stays lit, and a card beside it says what it is and how to use it.
//!
//! A tour is a list of steps, each pointing at a [`TourAnchor`]: a name
//! for a component that does not depend on the interface style, so the
//! same step lights the navigation wherever a style draws it. The UI tells
//! which anchors are on screen; everything else (where the run is, what a
//! missing anchor turns into, what is saved) is decided here. Steps only
//! explain: a tour never creates, changes or deletes the user's data.
//!
//! Besides the welcome tour, a screen can have a tour of its own (issue
//! #107), started from its "Tour this screen" button, Shift+F1 or the
//! Guide. The button carries a "new" mark from the first visit that finds
//! something to show until the tour is completed or dismissed, and again
//! when the tour's content changes; a screen tour never starts on its own.
//! A stage of a video project has its own tour too (issue #108), behind
//! "Tour this stage", under the same rules. So does a Settings tab
//! (issue #110, Networks), and the missed posts list carries its own: the
//! one tour that runs over the list, which every other tour waits behind.
//! Since issue #111 every place has one: Costs, the Jobs panel and each
//! Settings tab included.

use std::collections::HashMap;

use bardo_domain::{
    ProfileId, TourId, TourProgress, TourProgressRepository, TourState, UserProfile,
};

use crate::{AppError, Bardo, Destination, NavSection, SettingsTab, Stage, Text};

/// A component a tour step can point at. The arrangements tag the places and
/// parts they draw, wherever they draw them; screens tag their own
/// controls as later tours need them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TourAnchor {
    /// A section's places in the navigation.
    NavGroup(NavSection),
    /// One place in the navigation, pinned ones included.
    NavPlace(Destination),
    /// A screen's header: where it is, its title, its actions.
    Header,
    /// The project stages.
    Stages,
    /// Actions over the collection or the page.
    Toolbar,
    /// The items a screen holds.
    Collection,
    /// The selected item's properties, or the form that drives the
    /// collection.
    Inspector,
    /// What a page shows when it is not a collection.
    Content,
    /// The page's figures (the Render stage's length, frame, loudness and
    /// captions).
    Summary,
    /// The help button every screen's header has (#399).
    Help,
    /// One of a screen's own controls, tagged by the screen.
    Control(Control),
}

impl TourAnchor {
    /// Whether what it lights is in the inspector, on the places where a
    /// narrow window lays the inspector over the collection (Research,
    /// Themes, Scenes and Clips; #876).
    pub fn in_inspector(self) -> bool {
        match self {
            Self::Inspector => true,
            Self::Control(control) => matches!(
                control,
                Control::ResearchChannel
                    | Control::ResearchFormat
                    | Control::ResearchSeeds
                    | Control::ResearchRun
                    | Control::ThemesPick
                    | Control::ThemesSuggest
                    | Control::ThemesInLine
                    | Control::ThemesProjects
                    | Control::OwnIdea
                    | Control::SceneRedraw
                    | Control::SceneFound
                    | Control::SceneComposed
                    | Control::SceneCustom
                    | Control::SceneCustomWrite
                    | Control::SceneCustomClip
                    | Control::SceneThreeD
                    | Control::SceneThreeDClip
                    | Control::SceneThreeDDraw
                    | Control::SceneThreeDMap
                    | Control::SceneThreeDModel
                    | Control::SceneThreeDWritten
                    | Control::SceneThreeDWrite
                    | Control::SceneThreeDGround
                    | Control::SceneChat
                    | Control::ShotLook
                    | Control::EndCard
                    | Control::ProductCheck
                    | Control::ClipProductCheck
                    | Control::ClipMotion
                    | Control::ClipModel
                    | Control::ClipCost
                    | Control::ClipReview
                    | Control::ClipFollowOn
                    | Control::ClipMotionGuide
                    | Control::ClipDrafts
            ),
            _ => false,
        }
    }

    /// Whether Videos draws it over its list, not over an open video.
    pub fn on_the_video_list(self) -> bool {
        matches!(
            self,
            Self::Control(
                Control::ListedVideos | Control::NewVideo | Control::LooseNew | Control::LooseNewAd
            )
        )
    }
}

/// A screen's own control a tour step lights, where a part is too broad.
/// The screen tags it with `kit::anchor`, in every style alike.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Control {
    /// Research: the channel picker and the market it sets.
    ResearchChannel,
    /// Research: which format's lengths of video it measures (#857).
    ResearchFormat,
    /// Research: the niches or keywords to look up.
    ResearchSeeds,
    /// Research: Run research and Refresh all.
    ResearchRun,
    /// Themes: the channel and niche pickers, with the niche's scores.
    ThemesPick,
    /// Ideas: Suggest ideas and Rank again.
    ThemesSuggest,
    /// Themes: *Suggest in the line of a style* and its style pick.
    ThemesInLine,
    /// Themes: the first idea's title, priority and confidence.
    ThemeIdea,
    /// Themes: the reasons behind the first idea's ranking.
    ThemeReasons,
    /// Themes: Approve, Edit and Discard on the first idea that has them.
    ThemeActions,
    /// Themes: the projects started from the channel's ideas.
    ThemesProjects,
    /// Projects: the open project's name and the menu that switches it.
    ProjectSwitcher,
    /// Projects: who narrates the open project.
    ProjectNarrator,
    /// Projects: whether the open project is a Short or a long video.
    ProjectFormat,
    /// Projects: how the open project is produced, what the whole video
    /// costs in each mode, and its spend cap.
    ProjectMode,
    /// Projects: the button that opens the video's settings popup (#366).
    ProjectSettingsEdit,
    /// Projects: *Run ahead…*, which takes the next steps by itself (#506).
    RunAhead,
    /// Dossier: starting it, with the marks the video uses.
    DossierStart,
    /// Dossier: the Topic and Entries tabs.
    DossierTabs,
    /// Dossier: the marks the video uses (real facts, myths and legends,
    /// fiction).
    DossierMarks,
    /// Dossier: the entries, grouped by mark, each confirmed, rejected,
    /// edited or deleted.
    DossierEntries,
    /// Dossier: adding an entry by hand.
    DossierAdd,
    /// Dossier: confirming every waiting entry but those with numbers.
    DossierConfirmAll,
    /// Dossier: researching the topic in passes, at a depth, with an
    /// instruction (#436).
    DossierResearch,
    /// Dossier: the open questions later passes look up (#436).
    DossierQuestions,
    /// Dossier: the research runs and what each cost (#436).
    DossierRuns,
    /// Dossier: the AI review of the entries a research wrote (#794).
    DossierReview,
    /// Dossier: writing the story bible, the video's fiction (#437).
    DossierBible,
    /// Dossier › Media: adding a declared import (#439).
    DossierDeclare,
    /// Dossier › Media: the declared imports, with their basis (#439).
    DossierDeclared,
    /// Dossier › Media: footage imported in the editor, with *Declare
    /// another basis* (#439).
    DossierOwnFootage,
    /// Dossier › Media: footage whose credit can show on screen while it
    /// plays (#442).
    DossierCreditsOnScreen,
    /// Dossier › Media: the media terms the banks are searched with
    /// (#440).
    DossierMediaTerms,
    /// Dossier › Media: *Search the banks* and what the last search found
    /// and left out (#440).
    DossierBankSearch,
    /// Dossier › Media: the candidates, approved, waiting or rejected
    /// (#440).
    DossierPool,
    /// Dossier › Media: *Review the candidates*, what it costs and how far
    /// it got (#441).
    DossierMediaReview,
    /// Settings › Dossier: the default research depth (#436).
    SettingsResearchDepth,
    /// Settings › Dossier: the channels with a depth of their own.
    SettingsDossierChannels,
    /// Settings › Dossier: what a research sends.
    SettingsDossierSent,
    /// Settings › Dossier: the indexes looked up for leads before each
    /// pass (#672).
    SettingsIndexLeads,
    /// Settings › Dossier: the licences of found media and *Allow
    /// ShareAlike licences* (#439).
    SettingsLicences,
    /// Settings › Dossier: the model the media review reads thumbnails
    /// with (#441).
    SettingsReviewModel,
    /// Settings › Checks: the share of someone else's material above which
    /// the reuse notice shows.
    SettingsReuse,
    /// Settings › Checks: the limits of excerpts for commentary (#479).
    SettingsExcerpts,
    /// Settings › Checks: the variety notice (#476).
    SettingsVariety,
    /// Settings › Checks: the pacing check's limits (#475).
    SettingsPacing,
    /// Settings › Media banks: each bank, its switch and *Test search*
    /// (#440).
    SettingsMediaBanks,
    /// Settings › Media banks: a bank's key (Pexels's).
    SettingsBankKey,
    /// Settings › Media banks: the custom banks added from a description
    /// file, and *Add a bank from a file* (#443).
    SettingsCustomBanks,
    /// Settings › Media banks: what a search sends, and to whom.
    SettingsBankSent,
    /// Settings › Motion guides: the Rust renderer, its switch and
    /// whether it is on this computer (#624).
    SettingsGuideRust,
    /// Settings › Motion guides: the C++ renderer, likewise.
    SettingsGuideCpp,
    /// Settings › Motion guides: the default renderer (#624).
    SettingsGuideDefault,
    /// Settings › Custom scenes: the browsers found, each with its test
    /// (#742).
    SettingsBrowserFound,
    /// Settings › Custom scenes: *Test again* (#742).
    SettingsBrowserTest,
    /// Settings › Custom scenes: which browser films (#742).
    SettingsBrowserChoice,
    /// Settings › 3D scenes: the Blender in force, and which one (#734).
    SettingsBlender,
    /// Settings › 3D scenes: *Test*, and *Copy the report* (#734).
    SettingsBlenderTest,
    /// Settings › 3D scenes: the card or the processor that draws (#734).
    SettingsBlenderDevice,
    /// Brief: the product and the angle the ad project was approved from.
    BriefAngle,
    /// Brief: the claims the video uses, each switchable off.
    BriefClaims,
    /// Brief: the offer, the call to action, the link and the length.
    BriefWords,
    /// Brief: confirming it, which opens the Script stage.
    BriefConfirm,
    /// Script: the script's editor, or the button that generates it.
    ScriptBody,
    /// Script: a new version waiting beside the current one.
    ScriptReview,
    /// Script: Save, Discard changes, what should change and Regenerate.
    ScriptActions,
    /// Script: what the next generation would cost.
    ScriptEstimate,
    /// Script: an ad's claims check, and the button that checks again.
    ScriptClaims,
    /// Script: a video's dossier check, and the button that checks again
    /// (#438).
    ScriptDossierCheck,
    /// Script: how the script reads and sounds, by the model of the AI
    /// checks (#790).
    ScriptCheck,
    /// Script: the current script's details and prompt.
    ScriptDetails,
    /// Script: the music prompt.
    MusicPrompt,
    /// Script: making the video again for a channel in another language,
    /// and the versions made.
    ScriptVersions,
    /// Script: the music made from the prompt, and the button that
    /// composes it.
    MusicTrack,
    /// Narration: its title, out of date mark and details.
    NarrationStatus,
    /// Narration: generating it with the narrator's voice.
    NarrationGenerate,
    /// Narration: the player and the narrated words.
    NarrationPlayer,
    /// Narration: what is heard in it against its script (#795).
    NarrationCheck,
    /// Narration: importing a recording.
    NarrationImport,
    /// Narration: importing a capture, a recording of the user on camera.
    NarrationCapture,
    /// Capture: the recording, its voice and the user's confirmation.
    CaptureSummary,
    /// Capture: what the video's performed takes cost, its cap and the
    /// test take.
    CaptureTest,
    /// Capture: the takes.
    CaptureTakes,
    /// Capture: the first take's analysis and checks.
    CaptureAnalysis,
    /// Capture: the first take's control video, its review and approval.
    CaptureControl,
    /// Capture: the first take's performed clip: its take model, prompt,
    /// draft and final.
    CapturePerformed,
    /// Capture: removing the capture.
    CaptureRemove,
    /// Scenes: planning them and drawing the missing images.
    ScenesPlan,
    /// Scenes: All and Pending over the scenes.
    ScenesFilter,
    /// Scenes and Clips: the scenes as a table or as a gallery.
    ScenesViewSwitch,
    /// Who appears, a fact of the video beside its title: the world's
    /// characters the video picked.
    WhoAppears,
    /// Scenes: a version's scenes, placed on its own narration, from the
    /// toolbar.
    ScenesPlace,
    /// Scenes: drawing a scene's image again, or the new one to review.
    SceneRedraw,
    /// Scenes: what a scene of a video that is no ad shows, drawn or found
    /// media (#444).
    SceneFound,
    /// Scenes: a composed scene's design, its form, cues and entries, and
    /// the choice that turns a scene composed (#473).
    SceneComposed,
    /// Scenes: the AI check of the drawn pictures, a button of the
    /// toolbar (#791).
    PictureCheck,
    /// Scenes: the AI check of the scene plan, a button of the toolbar
    /// (#793).
    ScenePlanCheck,
    /// Clips: the AI check of the clips, a button of the toolbar (#792).
    ClipCheck,
    /// Scenes: *Compose now*, the composed scenes and pictures that wait
    /// for their clip, made for free (#473).
    ComposeNow,
    /// Scenes: *Custom* among what a scene shows (#742).
    SceneCustom,
    /// Scenes: what a custom scene must show, and *Write it* (#742).
    SceneCustomWrite,
    /// Scenes: a custom scene's clip, who made it, and changing it (#742).
    SceneCustomClip,
    /// Scenes: *Write custom scenes (n)*, over the list (#742).
    ScenesWriteCustom,
    /// Scenes: *3D* among what a scene shows (#735).
    SceneThreeD,
    /// Scenes: a 3D scene's clip and where it stands (#735).
    SceneThreeDClip,
    /// Scenes: *Draw it* and *Quick version*, with their times (#735).
    SceneThreeDDraw,
    /// Scenes: *Relief map* among what a 3D scene is made of (#735).
    SceneThreeDMap,
    /// Scenes: *3D model* among what a 3D scene is made of (#735).
    SceneThreeDModel,
    /// Scenes: *Written scene* among what a 3D scene is made of (#736).
    SceneThreeDWritten,
    /// Scenes: what a written 3D scene must show, and *Write it* (#736).
    SceneThreeDWrite,
    /// Scenes: *Write 3D scenes (n)*, over the list (#736).
    ScenesWriteThreeD,
    /// Scenes: *Fetch the ground* of a relief map (#735).
    SceneThreeDGround,
    /// Scenes: *Draw 3D scenes (n)*, over the list (#735).
    ScenesDrawThreeD,
    /// Scenes and Clips: the picked scene's chat, to adjust its image or
    /// its clip in words (#368, #369).
    SceneChat,
    /// Scenes: how an ad's picked product shot looks: its layout,
    /// position and backdrop (#285).
    ShotLook,
    /// Scenes: an ad's end card: its lines, offer, look and places
    /// (#281).
    EndCard,
    /// Scenes: checking the product in a scene of the product in use
    /// against the real one (#279).
    ProductCheck,
    /// Clips: checking the product in such a scene's clip (#279).
    ClipProductCheck,
    /// Clips: animating every scene without a clip.
    ClipsAnimate,
    /// Clips: the picked scene's motion prompt.
    ClipMotion,
    /// Clips: the picked scene's video model.
    ClipModel,
    /// Clips: how long the scene's next clip runs and what it costs.
    ClipCost,
    /// Clips: the scene's clip, and a new one to review.
    ClipReview,
    /// Clips: *Start from the previous scene* and its end on the image
    /// (#446).
    ClipFollowOn,
    /// Clips: the scene's motion guide, its approval (#625).
    ClipMotionGuide,
    /// Clips: a draft at 480p and the final made from it (#604).
    ClipDrafts,
    /// Personas: the voice and the way to pick one.
    PersonaVoice,
    /// Personas: the tone and the script style.
    PersonaStyle,
    /// Personas: the generation presets and the sample.
    PersonaPresets,
    /// Personas: the realistic synthetic voice flag.
    PersonaRealistic,
    /// Personas: Save, Duplicate and Export.
    PersonaShare,
    /// Personas: the look, drawn or a photo of the user.
    PersonaLook,
    /// World: the Characters, Places and Objects tabs.
    WorldKinds,
    /// World: a character's name, appearance and notes.
    WorldCharacter,
    /// World: a character's reference pictures, one per look.
    WorldPictures,
    /// World: a character's pose sheet, one per look.
    WorldPoseSheet,
    /// World: Save, Duplicate, Archive and Delete.
    WorldActions,
    /// Highlights: a source video's file, *Locate…* and the part to read.
    SourceFile,
    /// Highlights: the original's link.
    SourceLink,
    /// Highlights: the credit, each field with where it came from.
    SourceCredit,
    /// Highlights: the source's menu, with *Remove…*.
    SourceActions,
    /// Highlights: a source's *Details*, *Highlights* and *Transcript* tabs.
    SourceTabs,
    /// Highlights: *Read the video*, with what it sends and costs.
    SourceRead,
    /// Highlights: who speaks in the source, each with a name to type.
    SourcePeople,
    /// Highlights: the search over what is said in the source.
    SourceSearch,
    /// Highlights: *Find highlights…*, with what it sends and costs.
    SourceFind,
    /// Highlights: the highlights found or marked, to keep or discard.
    SourceHighlights,
    /// Highlights: *Make N highlights…*, with its options.
    SourceBatch,
    /// Highlights: the text and rhythm among the options of *Make N
    /// highlights…* (#713).
    BatchTouches,
    /// Highlights: the voice and the soundtrack in the options of *Make N
    /// highlights…* (#714).
    BatchSound,
    /// Highlights: the captions' other language, in the options of *Make N
    /// highlights…* (#718).
    BatchLanguages,
    /// Highlights: what a narrator says around each, in the options of
    /// *Make N highlights…* (#715).
    BatchParts,
    /// Highlights: the videos made, side by side.
    SourceResults,
    /// Highlights: *Schedule…*, which posts them in a batch.
    SourcePosting,
    /// Highlights: the player's buttons that mark one by hand.
    SourceMark,
    /// Highlight: what it was cut from, how the cut goes and what is said.
    HighlightCut,
    /// Highlight: the cut as it is now, playing (#905).
    HighlightVideo,
    /// Highlight: whom the video credits.
    HighlightCredit,
    /// Highlight: where the credit shows, each place with its switch.
    HighlightPlaces,
    /// Highlight: the highlight's voice and its soundtrack (#714).
    HighlightSound,
    /// Highlight: its captions in another language (#718).
    HighlightLanguages,
    /// Highlight: what a narrator says before it and after it (#715).
    HighlightParts,
    /// Products: the brief, what the product is and who it is for.
    ProductBrief,
    /// Products: the facts the ad may state, one per line.
    ProductFacts,
    /// Products: whose product it is.
    ProductOwnership,
    /// Products: the product's images, with the rights confirmation.
    ProductPictures,
    /// Products: cutting the product out of a photo, and the choice
    /// between the cutout and the card.
    ProductCutOut,
    /// Products: the logo for the end card.
    ProductLogo,
    /// Products: Save, Duplicate, Archive and Delete.
    ProductActions,
    /// Products: the switch between a product's brief and its sheet.
    ProductSheet,
    /// Products: the ways to fill the sheet, with the research on the web.
    ProductResearch,
    /// Products: the claims of the sheet, to confirm or reject.
    ProductClaims,
    /// Products: the channel an ad is for and the run that proposes ad
    /// angles.
    ProductAngles,
    /// Products: an ad angle, with what it says and its ranking.
    ProductAngleReview,
    /// Products: approving, editing or discarding an ad angle.
    ProductAngleActions,
    /// Styles: the Visual styles and Learned styles switch (#382).
    StylesParts,
    /// Styles: a learned style's name and its six sections.
    StyleSections,
    /// Styles: the render line a drawing model reads. Lit by pointers
    /// only since the tour's step on the sections covers it (#384).
    StyleRenderLine,
    /// Styles: the bar at the foot of a learned style's text, with Save.
    StyleActions,
    /// Styles: the *more* button beside a learned style's name, with
    /// what brings a style in, Delete and the sharing actions. Lit by
    /// pointers only: the tour holds its seven steps (#554).
    StyleMenu,
    /// Styles: a learned style's reference videos and *Add reference
    /// video* (#384).
    StyleReferenceVideos,
    /// World, Styles, Narrators, Products and Templates: the edited item's
    /// sharing: Shareable, what a linked copy follows, Export to another
    /// project, Make global and Save to file (#340).
    LibrarySharing,
    /// Templates: the versions of the template shown, newest first.
    TemplateVersions,
    /// Templates: whose template the open project uses, its own or the
    /// global one, and making it the project's own.
    TemplateSource,
    /// Templates: the instructions and the prompt.
    TemplateFields,
    /// Templates: the variables a template can use.
    TemplateVariables,
    /// Templates: Save as new version, Discard and Load Bardo's default.
    TemplateActions,
    /// Editor: the preview and its transport.
    EditorPreview,
    /// Edit: *Text and rhythm*, a highlight's tab in the bin (#713).
    EditorTouches,
    /// Editor: the tracks, their headers and the playhead.
    EditorTracks,
    /// Editor: the Select and Split tools.
    EditorTools,
    /// Editor: the Transition tool.
    EditorTransitions,
    /// Editor: Snap to words.
    EditorSnap,
    /// Editor: undo and redo.
    EditorUndo,
    /// Editor: the audio tracks' headers, with level, mute and solo.
    EditorMix,
    /// Editor: showing the captions, and their track.
    EditorCaptions,
    /// Editor: the 16:9 and 9:16 switch over the preview.
    EditorAspect,
    /// Editor: the finish of the cut, over the preview (#445).
    EditorFinish,
    /// Editor: the inspector's framing of a selected clip in a 9:16 cut,
    /// where a highlight's window follows who speaks (#710).
    EditorFraming,
    /// Editor: the inspector's motion of a selected still.
    EditorMotion,
    /// Editor: the inspector's sync and cover of a selected performed clip.
    EditorPerformed,
    /// Editor: AI cut suggestions.
    EditorSuggestions,
    /// Editor: the YouTube video's retention over the cut.
    EditorRetention,
    /// The editor: what the pacing check says of the cut (#475).
    EditorPacing,
    /// Editor: the way to the footage map of a file in the media (#477).
    EditorFootage,
    /// The editor: what the cut shows of works it comments on (#479).
    EditorExcerpts,
    /// Editor: Review & render.
    EditorRender,
    /// Render: the video as the picked network would get it, or its file
    /// (#905).
    RenderVideo,
    /// Render: the picked target's checks.
    RenderChecks,
    /// Render: the picked target's settings for this video (#360).
    RenderSettings,
    /// Render: the picked target's last file.
    RenderLast,
    /// Channels: the niche.
    ChannelNiche,
    /// Channels: the visual style, the themes and the aesthetic notes.
    ChannelLook,
    /// Channels: the language and the country.
    ChannelMarket,
    /// Channels: the default persona.
    ChannelPersona,
    /// Channels: the video format, Short or Long.
    ChannelFormat,
    /// Channels: the video model and the caption style.
    ChannelDefaults,
    /// Channels: how its composed scenes are drawn (#504).
    ChannelGraphics,
    /// Accounts: the first network account's name, handle and preset mark.
    AccountCard,
    /// Accounts: the first network account's Edit, which opens its
    /// metadata defaults and render preset.
    AccountEdit,
    /// Accounts: the first network account's render preset line.
    AccountPreset,
    /// Accounts: the first connection's state and its buttons.
    AccountConnection,
    /// Accounts: the buttons that add the networks still free.
    AccountAdd,
    /// Settings › Networks: where the credentials are kept, and why.
    CredentialsWhy,
    /// Settings › Networks: the first network's app credentials.
    CredentialsCard,
    /// Settings › Networks: the first card's Step by step.
    CredentialsSetup,
    /// Settings › Networks: the first card's Audits and reviews.
    CredentialsAudits,
    /// Settings › Networks: whether the first network's are saved.
    CredentialsState,
    /// Publish: the file that will be posted, playing (#905).
    PublishVideo,
    /// Publish: the picked network's title, description and tags, or the
    /// line saying they are not written yet.
    PublishMetadata,
    /// Publish: what the model of the AI checks says of the post texts
    /// (#796).
    PublishTextsCheck,
    /// Publish: the synthetic-content disclosure reminder.
    PublishDisclosure,
    /// Publish: where the picked network's credits go, their block and the
    /// free page re-check (#442).
    PublishCredits,
    /// Publish: a long video's YouTube thumbnail.
    PublishThumbnail,
    /// Publish: a long video's YouTube chapters.
    PublishChapters,
    /// Publish: the picked network's upload, or its review.
    PublishUpload,
    /// Publish: when the reviewed upload goes (or, for a TikTok draft,
    /// that it waits in the inbox).
    UploadWhen,
    /// Publish: the picked network's post, to mark as posted and link.
    PublishPost,
    /// Missed posts: the list.
    MissedList,
    /// Missed posts: the first post's Post now.
    MissedSend,
    /// Missed posts: the first post's New time.
    MissedNewTime,
    /// Missed posts: the first post's Cancel.
    MissedCancel,
    /// Missed posts: Decide later.
    MissedLater,
    /// Performance: where the picked post's viewers leave.
    PerformanceDrops,
    /// Costs: the month shown and the arrows that change it.
    CostsMonth,
    /// Costs: each paid provider's month against its budget.
    CostsBudgets,
    /// Costs: the rate table that prices each model.
    CostsRates,
    /// Costs: spend by channel.
    CostsChannels,
    /// Costs: the videos that cost the most.
    CostsVideos,
    /// Costs: spend by project and the project filter.
    CostsProjects,
    /// Jobs: the panel and its groups.
    JobsPanel,
    /// Jobs: the project filter.
    JobsFilter,
    /// The title bar's project switcher, on every screen.
    OpenProject,
    /// The title bar's *Search or go to…*, on every screen (#407).
    SearchField,
    /// Videos, with *No project* open: *New loose video*.
    LooseNew,
    LooseNewAd,
    /// Videos: the way from the open video to the list of videos.
    VideoList,
    /// Videos: *New video*, over the list (#901).
    NewVideo,
    /// Videos: the videos of the list, those in progress first (#879).
    ListedVideos,
    /// Themes: *Write my own idea*.
    OwnIdea,
    /// Overview: the steps of the first use (#902).
    OverviewFirstSteps,
    /// Overview: the videos in progress.
    OverviewVideos,
    /// Overview: the featured video's next step and its Continue.
    OverviewNextStep,
    /// Overview: the videos much like their channel's last ones (#476).
    OverviewVariety,
    /// Overview: the ideas waiting for the user.
    OverviewIdeas,
    /// Overview: the project's channels, spending and narrators.
    OverviewProject,
    /// The global library's tabs.
    LibraryTabs,
    /// Jobs: the first job's progress bar.
    JobProgress,
    /// Jobs: the first Cancel.
    JobCancel,
    /// Jobs: the first Retry.
    JobRetry,
    /// Settings › Who does the work: which decision engine ranks and scores.
    DecisionEngine,
    /// Settings › Who does the work: the analysis limit, the most minutes of one
    /// reference video Bardo analyses (#384). Lit by pointers only.
    AnalysisLimit,
    /// Settings › Keys and plans: where the keys are kept.
    KeysKept,
    /// Settings › Keys and plans: the first provider's card.
    KeyCard,
    /// Settings › Keys and plans: the first card's Step by step.
    KeySetup,
    /// Settings › Keys and plans: the first Test key.
    KeyTest,
    /// Settings › Keys and plans: the first plan Bardo signs in to (ADR-0028).
    PlanCard,
    /// Settings › Keys and plans: the Claude plan's card (ADR-0060).
    ClaudePlanCard,
    /// Settings › Keys and plans: the Google AI plan's card (#577).
    GooglePlanCard,
    /// Settings › Keys and plans: the ChatGPT plan's card (#571, on since #590).
    ChatGptPlanCard,
    /// Settings › Who does the work: which way Claude text goes, key or plan (#548).
    ClaudeRoute,
    /// Settings › Who does the work: which way Google's text goes, Gemini key or
    /// Google AI plan (#578).
    GoogleRoute,
    /// Settings › Who does the work: which way OpenAI's text goes, OpenAI key or
    /// ChatGPT plan (#572, on since #590).
    OpenAiRoute,
    /// Settings › Who does the work: who writes the text (#570).
    TextProvider,
    /// Settings › Who does the work: who does the AI checks (#787).
    AiChecks,
    /// Settings › Who does the work: who writes custom scenes (#742).
    SceneWriting,
    /// Settings › Who does the work: which model of theirs reads the scenes'
    /// pictures (#791).
    PictureCheckModel,
    /// Settings › Who does the work: who researches on the web (#570).
    ResearchProvider,
    /// Settings › Who does the work: the picture model (#573).
    PictureModel,
    /// Settings › Who does the work: whether each video can have its own models
    /// (#607).
    ModelsPerVideo,
    /// Settings › Who does the work: who transcribes recordings (#574).
    TranscriptionProvider,
    /// Settings › Who does the work: the model ElevenLabs' voices read with (#732).
    NarrationModel,
    /// Settings › Who does the work: who analyses reference videos' files (#588).
    VideoAnalysisProvider,
    /// Settings › Appearance: the interface styles.
    AppearanceStyle,
    /// Settings › Appearance: how a video's scenes are shown.
    AppearanceScenesView,
    /// Settings › Appearance: the interface themes.
    AppearanceTheme,
    /// Settings › Appearance: the mode (light, dark, or as Windows).
    AppearanceFollow,
    /// Settings › Appearance: the accent.
    AppearanceAccent,
    /// Settings › Appearance: the density.
    AppearanceDensity,
    /// Settings › Appearance: the interface size.
    AppearanceSize,
    /// Settings › Appearance: how the sidebar shows.
    AppearanceSidebar,
    /// Settings › Appearance: the screen Bardo opens on.
    AppearanceStartScreen,
    /// The title bar's Appearance button, on every screen.
    AppearanceButton,
    /// Settings › Appearance: the interface language.
    AppearanceLanguage,
    /// Settings › Appearance: "Offer tours on new screens".
    AppearanceTours,
    /// Settings › Appearance: where the scene chat opens (#371).
    AppearanceChatPlacement,
    /// Settings › Appearance: which model answers Ask Bardo (#422).
    AppearanceHelpModel,
    /// Settings › Metrics: when metrics sync on start.
    MetricsSync,
    /// Settings › Publishing: "Publish while Bardo is closed".
    AgentSwitch,
    /// Settings › Publishing: whether the agent is running.
    AgentStatus,
    /// Settings › About: Bardo's version.
    AboutVersion,
    /// Settings › About: updates, their switch and the newer release.
    AboutUpdates,
    /// Settings › About: the FFmpeg Bardo ships, its license and source.
    AboutFfmpeg,
    /// Settings › About: the third-party notices.
    AboutNotices,
    /// Settings › About: export diagnostics and open the logs folder.
    AboutDiagnostics,
    /// Settings › About: the privacy policy, YouTube's terms and deleting
    /// YouTube data.
    AboutPrivacy,
    /// Settings › Backup: include media, and Back up.
    BackupCreate,
    /// Settings › Backup: the weekly backups and their list.
    BackupAutomatic,
    /// Settings › Backup: Restore from a file.
    BackupRestore,
    /// Settings › Backup: export and import a settings file.
    BackupSettingsFile,
    /// Settings › Storage: the base folder and why it is where it is.
    StorageBaseFolder,
    /// Settings › Storage: Change… and Use the default.
    StorageChange,
    /// Settings › Storage: how existing media moves into project folders.
    StorageMove,
    /// Settings › This project: what a project's own key does.
    ProjectKeysKept,
    /// Settings › This project: the first provider's row, which opens for
    /// it.
    ProjectKeyCard,
    /// Settings › This project: the first own key's budget, in its row,
    /// which opens for it.
    ProjectKeyBudget,
    /// Products, in a project or the global library: *New product*. Only
    /// pointers light it (a pointer-only anchor, #418).
    NewProduct,
}

/// A place a step opens before it shows, so its anchor is on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TourPlace {
    /// A screen; Videos on the open video, which lies under its list.
    Screen(Destination),
    /// Videos on its list of videos.
    VideoList,
    /// A stage of the open video project.
    Stage(Stage),
    /// A tab of the Settings screen.
    Settings(SettingsTab),
    /// The missed posts list, over the window while it holds posts.
    Missed,
}

/// Where a step's card goes beside its lit component. A side without
/// room flips to the other one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The side the arrangement leaves open around the component: right of a
    /// sidebar, below a top bar.
    Open,
    Right,
    Left,
    Below,
    Above,
}

/// What a step does when its component is not on screen (a screen with no
/// items yet, a part the arrangement does not draw).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhenMissing {
    /// Go on to the next step in the direction the user was going.
    Skip,
    /// Light the part that holds the component instead.
    LightPart(TourAnchor),
    /// Light another component that takes its place on other screens
    /// (an ad's claims check, a video's dossier check), or go on when
    /// neither is there.
    LightOrSkip(TourAnchor),
    /// Show the card in the middle, with nothing lit.
    Center,
}

/// A section of the user guide a step's "Learn more" opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuideRef {
    /// A page's id: its file name in `docs/guide/<language>/`.
    pub page: &'static str,
    pub section: &'static str,
}

/// One step: what it lights, where it goes first, what its card says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TourStep {
    /// Names the step's texts: `tour.<tour>.<key>.title` and `.body`.
    pub key: &'static str,
    /// `None` for a card in the middle with nothing lit.
    pub anchor: Option<TourAnchor>,
    pub place: Option<TourPlace>,
    pub side: Side,
    pub when_missing: WhenMissing,
    /// Where the guide says more, behind the card's "Learn more".
    pub guide: Option<GuideRef>,
}

impl TourStep {
    /// A step that lights `anchor`, with its card on the open side.
    const fn at(key: &'static str, anchor: TourAnchor) -> Self {
        Self {
            key,
            anchor: Some(anchor),
            place: None,
            side: Side::Open,
            when_missing: WhenMissing::Center,
            guide: None,
        }
    }

    /// A card in the middle with nothing lit.
    const fn centered(key: &'static str) -> Self {
        Self {
            key,
            anchor: None,
            place: None,
            side: Side::Open,
            when_missing: WhenMissing::Center,
            guide: None,
        }
    }

    /// The step opens `place` first, so a tour started or resumed elsewhere
    /// shows its screen or stage.
    const fn on(self, place: TourPlace) -> Self {
        Self {
            place: Some(place),
            ..self
        }
    }

    /// What the step does when its component is missing (the default
    /// shows the card in the middle).
    const fn missing(self, when_missing: WhenMissing) -> Self {
        Self {
            when_missing,
            ..self
        }
    }

    /// The step's "Learn more" opens `page` at `section`.
    const fn learn(self, page: &'static str, section: &'static str) -> Self {
        Self {
            guide: Some(GuideRef { page, section }),
            ..self
        }
    }
}

/// A tour's steps and its content version. Raise the version when the
/// steps change enough that someone who saw them should see them again: the
/// tour shows as new, and never restarts on its own.
#[derive(Debug, PartialEq, Eq)]
pub struct Tour {
    pub id: TourId,
    pub version: u32,
    /// The screen or stage it explains, whose "Tour this screen" or "Tour
    /// this stage" starts it; `None` for the welcome tour.
    pub place: Option<TourPlace>,
    pub steps: &'static [TourStep],
}

/// The first-run tour: the pillars, the keys, jobs, costs and where help
/// lives. Every step lights the title bar, the navigation or the help
/// button, which every screen shows.
pub const WELCOME: Tour = Tour {
    id: TourId::Welcome,
    version: 6,
    place: None,
    steps: &[
        TourStep::centered("intro").learn("what-bardo-is", "flow"),
        TourStep::at("projects", TourAnchor::Control(Control::OpenProject))
            .learn("your-projects", "switcher"),
        TourStep::at("search", TourAnchor::Control(Control::SearchField))
            .learn("what-bardo-is", "search"),
        TourStep::at("project", TourAnchor::NavGroup(NavSection::Project))
            .learn("overview", "next-steps"),
        TourStep::at("library", TourAnchor::NavGroup(NavSection::Library))
            .learn("global-library", "tabs"),
        TourStep::at("settings", TourAnchor::NavPlace(Destination::Settings))
            .learn("api-keys", "providers"),
        TourStep::at("jobs", TourAnchor::NavPlace(Destination::Jobs)).learn("jobs", "panel"),
        TourStep::at("costs", TourAnchor::NavPlace(Destination::Costs)).learn("costs", "budgets"),
        TourStep::at("guide", TourAnchor::NavPlace(Destination::Guide)).learn("shortcuts", "guide"),
        TourStep::at("help", TourAnchor::Help).learn("what-bardo-is", "screen"),
    ],
};

/// A step of a screen's tour: it lights `anchor` on `screen`.
const fn on(screen: Destination, key: &'static str, anchor: TourAnchor) -> TourStep {
    TourStep::at(key, anchor).on(TourPlace::Screen(screen))
}

/// A step of a stage's tour: it lights `anchor` at `stage` of the open
/// project.
const fn at_stage(stage: Stage, key: &'static str, anchor: TourAnchor) -> TourStep {
    TourStep::at(key, anchor).on(TourPlace::Stage(stage))
}

const fn control(control: Control) -> TourAnchor {
    TourAnchor::Control(control)
}

/// Overview: the videos in progress, the next step, the ideas waiting
/// and the project beside them.
pub const OVERVIEW: Tour = {
    const AT: Destination = Destination::Overview;
    const PAGE: &str = "overview";
    const CONTENT: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::Overview,
        version: 4,
        place: Some(TourPlace::Screen(AT)),
        steps: &[
            on(AT, "videos", control(Control::OverviewVideos))
                .missing(CONTENT)
                .learn(PAGE, "videos"),
            on(AT, "next", control(Control::OverviewNextStep))
                .missing(CONTENT)
                .learn(PAGE, "next-steps"),
            // Only a channel whose videos are alike shows it.
            on(AT, "variety", control(Control::OverviewVariety))
                .missing(WhenMissing::Skip)
                .learn(PAGE, "variety"),
            on(AT, "ideas", control(Control::OverviewIdeas))
                .missing(CONTENT)
                .learn(PAGE, "ideas"),
            on(AT, "project", control(Control::OverviewProject))
                .missing(CONTENT)
                .learn(PAGE, "project"),
        ],
    }
};

/// The global library: its tabs, what each holds, and how it relates to
/// the project's own entries.
pub const LIBRARY: Tour = {
    const AT: Destination = Destination::Library;
    const PAGE: &str = "global-library";
    Tour {
        id: TourId::Library,
        version: 3,
        place: Some(TourPlace::Screen(AT)),
        steps: &[
            on(AT, "tabs", control(Control::LibraryTabs))
                .missing(WhenMissing::LightPart(TourAnchor::Header))
                .learn(PAGE, "tabs"),
            on(AT, "items", TourAnchor::Collection)
                .missing(WhenMissing::LightPart(TourAnchor::Header))
                .learn(PAGE, "libraries"),
            on(AT, "projects", TourAnchor::Header).learn(PAGE, "projects"),
        ],
    }
};

/// Research: the market, the niches, a run and its quota, the results.
pub const RESEARCH: Tour = {
    const AT: Destination = Destination::Research;
    const PAGE: &str = "niche-research";
    Tour {
        id: TourId::Research,
        version: 2,
        place: Some(TourPlace::Screen(AT)),
        steps: &[
            on(AT, "channel", TourAnchor::Control(Control::ResearchChannel))
                .missing(WhenMissing::LightPart(TourAnchor::Inspector))
                .learn(PAGE, "market"),
            on(AT, "format", TourAnchor::Control(Control::ResearchFormat))
                .missing(WhenMissing::LightPart(TourAnchor::Inspector))
                .learn(PAGE, "format"),
            on(AT, "seeds", TourAnchor::Control(Control::ResearchSeeds))
                .missing(WhenMissing::LightPart(TourAnchor::Inspector))
                .learn(PAGE, "seeds"),
            // A running job shows its progress in place of the buttons.
            on(AT, "run", TourAnchor::Control(Control::ResearchRun))
                .missing(WhenMissing::LightPart(TourAnchor::Inspector))
                .learn(PAGE, "run"),
            on(AT, "results", TourAnchor::Collection).learn(PAGE, "results"),
            on(AT, "next", TourAnchor::NavPlace(Destination::Themes)).learn(PAGE, "next"),
        ],
    }
};

/// Themes: the niche, suggesting ideas, an idea's ranking and reasons,
/// reviewing it, and the projects approved ideas start.
pub const THEMES: Tour = {
    const AT: Destination = Destination::Themes;
    const PAGE: &str = "themes-ranking";
    const IDEAS: WhenMissing = WhenMissing::LightPart(TourAnchor::Collection);
    Tour {
        id: TourId::Themes,
        version: 3,
        place: Some(TourPlace::Screen(AT)),
        steps: &[
            on(AT, "pick", TourAnchor::Control(Control::ThemesPick))
                .missing(WhenMissing::LightPart(TourAnchor::Inspector))
                .learn(PAGE, "pick"),
            on(AT, "suggest", TourAnchor::Control(Control::ThemesSuggest))
                .missing(WhenMissing::LightPart(TourAnchor::Inspector))
                .learn(PAGE, "suggest"),
            on(AT, "idea", TourAnchor::Control(Control::ThemeIdea))
                .missing(IDEAS)
                .learn(PAGE, "ranking"),
            on(AT, "reasons", TourAnchor::Control(Control::ThemeReasons))
                .missing(IDEAS)
                .learn(PAGE, "reasons"),
            on(AT, "review", TourAnchor::Control(Control::ThemeActions))
                .missing(IDEAS)
                .learn(PAGE, "review"),
            on(AT, "projects", TourAnchor::Control(Control::ThemesProjects))
                .missing(WhenMissing::LightPart(TourAnchor::Inspector))
                .learn(PAGE, "projects"),
            on(AT, "own", TourAnchor::Control(Control::OwnIdea))
                .missing(WhenMissing::LightPart(TourAnchor::Inspector))
                .learn(PAGE, "own-idea"),
        ],
    }
};

/// Performance: the channel's posts, a post's numbers and where its
/// viewers leave, syncing, and where posts are linked.
pub const PERFORMANCE: Tour = {
    const AT: Destination = Destination::Performance;
    const PAGE: &str = "performance-metrics";
    Tour {
        id: TourId::Performance,
        version: 2,
        place: Some(TourPlace::Screen(AT)),
        steps: &[
            on(AT, "channel", TourAnchor::Header).learn(PAGE, "channel"),
            on(AT, "posts", TourAnchor::Collection).learn(PAGE, "posts"),
            on(AT, "numbers", TourAnchor::Inspector)
                .missing(WhenMissing::Skip)
                .learn(PAGE, "numbers"),
            // Only a YouTube post with a retention curve has drops.
            on(AT, "drops", control(Control::PerformanceDrops))
                .missing(WhenMissing::Skip)
                .learn(PAGE, "drops"),
            on(AT, "sync", TourAnchor::Toolbar)
                .missing(WhenMissing::Skip)
                .learn(PAGE, "sync"),
            on(AT, "link", TourAnchor::NavPlace(Destination::Videos)).learn(PAGE, "link"),
        ],
    }
};

/// Projects: the list of videos, then the open one: the project and its
/// narrator, its format, length, visual style and production mode, changing
/// them in the settings popup, the stages and how they open, and what the
/// project has cost.
pub const PROJECTS: Tour = {
    const AT: Destination = Destination::Videos;
    const PAGE: &str = "projects";
    const HEADER: WhenMissing = WhenMissing::LightPart(TourAnchor::Header);
    Tour {
        id: TourId::Projects,
        version: 13,
        place: Some(TourPlace::Screen(AT)),
        steps: &[
            TourStep::at("list", control(Control::ListedVideos))
                .on(TourPlace::VideoList)
                .missing(HEADER)
                .learn(PAGE, "list"),
            on(AT, "switcher", control(Control::ProjectSwitcher))
                .missing(HEADER)
                .learn(PAGE, "switch"),
            on(AT, "narrator", control(Control::ProjectNarrator))
                .missing(HEADER)
                .learn(PAGE, "narrator"),
            on(AT, "format", control(Control::ProjectFormat))
                .missing(HEADER)
                .learn(PAGE, "format"),
            on(AT, "mode", control(Control::ProjectMode))
                .missing(HEADER)
                .learn(PAGE, "mode"),
            on(AT, "edit", control(Control::ProjectSettingsEdit))
                .missing(HEADER)
                .learn(PAGE, "settings"),
            on(AT, "stages", TourAnchor::Stages).learn(PAGE, "stages"),
            on(AT, "loose", control(Control::LooseNew))
                .missing(HEADER)
                .learn(PAGE, "loose-videos"),
        ],
    }
};

/// Dossier: starting it, the tabs, the marks, adding an entry, the
/// entries, confirming the waiting ones and running the video ahead.
pub const DOSSIER: Tour = {
    const AT: Stage = Stage::Dossier;
    const PAGE: &str = "dossier";
    const PAGE_PART: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::Dossier,
        version: 4,
        place: Some(TourPlace::Stage(AT)),
        steps: &[
            at_stage(AT, "start", control(Control::DossierStart))
                .missing(PAGE_PART)
                .learn(PAGE, "start"),
            at_stage(AT, "tabs", control(Control::DossierTabs))
                .missing(PAGE_PART)
                .learn(PAGE, "research-tab"),
            at_stage(AT, "marks", control(Control::DossierMarks))
                .missing(PAGE_PART)
                .learn(PAGE, "marks"),
            at_stage(AT, "add", control(Control::DossierAdd))
                .missing(PAGE_PART)
                .learn(PAGE, "entries"),
            at_stage(AT, "entries", control(Control::DossierEntries))
                .missing(PAGE_PART)
                .learn(PAGE, "entries"),
            at_stage(AT, "confirm-all", control(Control::DossierConfirmAll))
                .missing(PAGE_PART)
                .learn(PAGE, "review"),
            // A video past Script, or running ahead already, offers none.
            at_stage(AT, "run-ahead", control(Control::RunAhead))
                .missing(WhenMissing::LightPart(TourAnchor::Header))
                .learn(PAGE, "run-ahead"),
        ],
    }
};

/// Brief: the product and the angle, the claims this video uses, its
/// offer, call to action, link and length, and confirming it.
pub const BRIEF: Tour = {
    const AT: Stage = Stage::Brief;
    const PAGE: &str = "brief";
    const PAGE_PART: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::Brief,
        version: 1,
        place: Some(TourPlace::Stage(AT)),
        steps: &[
            at_stage(AT, "angle", control(Control::BriefAngle))
                .missing(PAGE_PART)
                .learn(PAGE, "angle"),
            at_stage(AT, "claims", control(Control::BriefClaims))
                .missing(PAGE_PART)
                .learn(PAGE, "claims"),
            at_stage(AT, "words", control(Control::BriefWords))
                .missing(PAGE_PART)
                .learn(PAGE, "words"),
            at_stage(AT, "confirm", control(Control::BriefConfirm))
                .missing(PAGE_PART)
                .learn(PAGE, "confirm"),
        ],
    }
};

/// Highlight: the part a highlight's video was cut from, whom it credits
/// and where (#709).
pub const HIGHLIGHT: Tour = {
    const AT: Stage = Stage::Highlight;
    const PAGE: &str = "highlight";
    const PAGE_PART: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::Highlight,
        version: 4,
        place: Some(TourPlace::Stage(AT)),
        steps: &[
            at_stage(AT, "cut", control(Control::HighlightCut))
                .missing(PAGE_PART)
                .learn(PAGE, "cut"),
            // Not cut yet: there is nothing to play.
            at_stage(AT, "video", control(Control::HighlightVideo))
                .missing(WhenMissing::Skip)
                .learn(PAGE, "video"),
            at_stage(AT, "parts", control(Control::HighlightParts))
                .missing(PAGE_PART)
                .learn(PAGE, "narrated"),
            at_stage(AT, "credit", control(Control::HighlightCredit))
                .missing(PAGE_PART)
                .learn(PAGE, "credit"),
            at_stage(AT, "places", control(Control::HighlightPlaces))
                .missing(PAGE_PART)
                .learn(PAGE, "places"),
        ],
    }
};

/// Script: writing or generating it and saving edits, a new version to
/// review, what a generation costs, an ad's claims check, a video's
/// dossier check, where the script came from, the music, and versions in
/// other languages.
pub const SCRIPT: Tour = {
    const AT: Stage = Stage::Script;
    const PAGE: &str = "script";
    const PAGE_PART: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::Script,
        version: 8,
        place: Some(TourPlace::Stage(AT)),
        steps: &[
            at_stage(AT, "write", control(Control::ScriptBody))
                .missing(PAGE_PART)
                .learn(PAGE, "write"),
            // No new version waiting: the buttons that ask for one.
            at_stage(AT, "review", control(Control::ScriptReview))
                .missing(WhenMissing::LightPart(control(Control::ScriptActions)))
                .learn(PAGE, "review"),
            at_stage(AT, "cost", control(Control::ScriptEstimate))
                .missing(WhenMissing::Skip)
                .learn(PAGE, "cost"),
            // The check every script has (#790), right under the one
            // against an ad's claims or a video's dossier (#438).
            at_stage(AT, "claims", control(Control::ScriptCheck))
                .missing(WhenMissing::LightOrSkip(control(Control::ScriptClaims)))
                .learn(PAGE, "script-check"),
            at_stage(AT, "details", control(Control::ScriptDetails))
                .missing(WhenMissing::Skip)
                .learn(PAGE, "details"),
            at_stage(AT, "music", control(Control::MusicPrompt))
                .missing(WhenMissing::Skip)
                .learn(PAGE, "music"),
            at_stage(AT, "versions", control(Control::ScriptVersions))
                .missing(WhenMissing::Skip)
                .learn(PAGE, "versions"),
        ],
    }
};

/// Narration: generating it with the narrator's voice, playing it, when
/// it is out of date, importing a recording or a capture.
pub const NARRATION: Tour = {
    const AT: Stage = Stage::Narration;
    const PAGE: &str = "narration";
    const PAGE_PART: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::Narration,
        version: 4,
        place: Some(TourPlace::Stage(AT)),
        steps: &[
            // A running job, or a narrator whose voice cannot read yet,
            // hides the button.
            at_stage(AT, "generate", control(Control::NarrationGenerate))
                .missing(PAGE_PART)
                .learn(PAGE, "generate"),
            at_stage(AT, "play", control(Control::NarrationPlayer))
                .missing(WhenMissing::Skip)
                .learn(PAGE, "play"),
            at_stage(AT, "check", control(Control::NarrationCheck))
                .missing(WhenMissing::Skip)
                .learn(PAGE, "check"),
            at_stage(AT, "stale", control(Control::NarrationStatus))
                .missing(PAGE_PART)
                .learn(PAGE, "stale"),
            at_stage(AT, "import", control(Control::NarrationImport))
                .missing(WhenMissing::Skip)
                .learn(PAGE, "import"),
            at_stage(AT, "capture", control(Control::NarrationCapture))
                .missing(WhenMissing::Skip)
                .learn(PAGE, "capture"),
        ],
    }
};

/// Capture: the recording and its voice, the video's cap and the test
/// take, the takes and their cuts, a take's mode and analysis, its control
/// video, a take's performed clip, and removing the capture.
pub const CAPTURE: Tour = {
    const AT: Stage = Stage::Capture;
    const PAGE: &str = "capture";
    const PAGE_PART: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::Capture,
        version: 6,
        place: Some(TourPlace::Stage(AT)),
        steps: &[
            at_stage(AT, "recording", control(Control::CaptureSummary))
                .missing(PAGE_PART)
                .learn(PAGE, "player"),
            at_stage(AT, "test", control(Control::CaptureTest))
                .missing(PAGE_PART)
                .learn(PAGE, "test"),
            at_stage(AT, "takes", control(Control::CaptureTakes))
                .missing(PAGE_PART)
                .learn(PAGE, "takes"),
            at_stage(AT, "analysis", control(Control::CaptureAnalysis))
                .missing(PAGE_PART)
                .learn(PAGE, "analysis"),
            at_stage(AT, "control", control(Control::CaptureControl))
                .missing(PAGE_PART)
                .learn(PAGE, "control"),
            at_stage(AT, "performed", control(Control::CapturePerformed))
                .missing(PAGE_PART)
                .learn(PAGE, "performed"),
            at_stage(AT, "remove", control(Control::CaptureRemove))
                .missing(PAGE_PART)
                .learn(PAGE, "remove"),
        ],
    }
};

/// Scenes: planning them, the scene list, a scene's image and prompt (and
/// an ad's product shot and its look),
/// drawing it again (one scene, or all those in another style), the
/// filter, fitting them to a new narration or planning again, and placing a
/// version's scenes on its narration.
pub const SCENES: Tour = {
    const AT: Stage = Stage::Scenes;
    const PAGE: &str = "scenes";
    const TOOLBAR: WhenMissing = WhenMissing::LightPart(TourAnchor::Toolbar);
    Tour {
        id: TourId::Scenes,
        version: 20,
        place: Some(TourPlace::Stage(AT)),
        steps: &[
            // Before the plan: the characters it gets as fixed cast.
            at_stage(AT, "who", control(Control::WhoAppears))
                .missing(WhenMissing::Skip)
                .learn(PAGE, "who-appears"),
            at_stage(AT, "plan", control(Control::ScenesPlan))
                .missing(TOOLBAR)
                .learn(PAGE, "plan"),
            at_stage(AT, "list", TourAnchor::Collection).learn(PAGE, "list"),
            // No scene picked: nothing to show beside the list.
            at_stage(AT, "scene", TourAnchor::Inspector)
                .missing(WhenMissing::Skip)
                .learn(PAGE, "scene"),
            at_stage(AT, "redraw", control(Control::SceneRedraw))
                .missing(WhenMissing::LightPart(TourAnchor::Inspector))
                .learn(PAGE, "redraw"),
            // A scene Bardo draws itself from what you type (#473), and one
            // a model writes for it (#742).
            at_stage(AT, "composed", control(Control::SceneComposed))
                .missing(WhenMissing::LightPart(TourAnchor::Inspector))
                .learn(PAGE, "composed"),
            // Only on a version whose scenes wait for its narration.
            at_stage(AT, "place", control(Control::ScenesPlace))
                .missing(WhenMissing::Skip)
                .learn(PAGE, "place"),
        ],
    }
};

/// Clips: animating scenes, the motion prompt, the video model, reviewing
/// a new clip, and what a clip costs.
pub const CLIPS: Tour = {
    const AT: Stage = Stage::Clips;
    const PAGE: &str = "clips";
    const SCENE: WhenMissing = WhenMissing::LightPart(TourAnchor::Inspector);
    Tour {
        id: TourId::Clips,
        version: 12,
        place: Some(TourPlace::Stage(AT)),
        steps: &[
            at_stage(AT, "animate", control(Control::ClipsAnimate))
                .missing(WhenMissing::LightPart(TourAnchor::Toolbar))
                .learn(PAGE, "animate"),
            at_stage(AT, "motion", control(Control::ClipMotion))
                .missing(SCENE)
                .learn(PAGE, "motion"),
            at_stage(AT, "model", control(Control::ClipModel))
                .missing(SCENE)
                .learn(PAGE, "model"),
            at_stage(AT, "review", control(Control::ClipReview))
                .missing(SCENE)
                .learn(PAGE, "review"),
            // A clip that starts from the scene before (#446).
            at_stage(AT, "follow-on", control(Control::ClipFollowOn))
                .missing(SCENE)
                .learn(PAGE, "follow-on"),
            // The scene chat on the clip (#369, #370).
            at_stage(AT, "chat", control(Control::SceneChat))
                .missing(SCENE)
                .learn(PAGE, "chat"),
            at_stage(AT, "cost", control(Control::ClipCost))
                .missing(WhenMissing::LightPart(control(Control::ClipModel)))
                .learn(PAGE, "cost"),
        ],
    }
};

/// Personas: the library, a persona's voice, tone and script style,
/// presets, sharing it, the realistic voice flag and its look.
pub const PERSONAS: Tour = {
    const AT: Destination = Destination::Narrators;
    const PAGE: &str = "personas";
    const FORM: WhenMissing = WhenMissing::LightPart(TourAnchor::Inspector);
    Tour {
        id: TourId::Personas,
        version: 5,
        place: Some(TourPlace::Screen(AT)),
        steps: &[
            on(AT, "library", TourAnchor::Collection).learn(PAGE, "library"),
            on(AT, "voice", control(Control::PersonaVoice))
                .missing(FORM)
                .learn(PAGE, "voice"),
            on(AT, "style", control(Control::PersonaStyle))
                .missing(FORM)
                .learn(PAGE, "style"),
            on(AT, "presets", control(Control::PersonaPresets))
                .missing(FORM)
                .learn(PAGE, "presets"),
            on(AT, "share", control(Control::PersonaShare))
                .missing(FORM)
                .learn(PAGE, "share"),
            on(AT, "realistic", control(Control::PersonaRealistic))
                .missing(FORM)
                .learn(PAGE, "realistic"),
            on(AT, "look", control(Control::PersonaLook))
                .missing(FORM)
                .learn(PAGE, "look"),
        ],
    }
};

/// World: the Characters, Places and Objects tabs, the list, then one item:
/// keeping the world tidy, its reference pictures, its appearance and notes,
/// a character's pose sheet and sharing, in the order the form shows them.
pub const WORLD: Tour = {
    const AT: Destination = Destination::World;
    const PAGE: &str = "world";
    const FORM: WhenMissing = WhenMissing::LightPart(TourAnchor::Inspector);
    Tour {
        id: TourId::World,
        version: 5,
        place: Some(TourPlace::Screen(AT)),
        steps: &[
            on(AT, "kinds", control(Control::WorldKinds)).learn(PAGE, "kinds"),
            on(AT, "characters", TourAnchor::Collection).learn(PAGE, "characters"),
            on(AT, "actions", control(Control::WorldActions))
                .missing(FORM)
                .learn(PAGE, "archive"),
            on(AT, "pictures", control(Control::WorldPictures))
                .missing(FORM)
                .learn(PAGE, "pictures"),
            on(AT, "character", control(Control::WorldCharacter))
                .missing(FORM)
                .learn(PAGE, "appearance"),
            on(AT, "poses", control(Control::WorldPoseSheet))
                .missing(FORM)
                .learn(PAGE, "poses"),
            on(AT, "sharing", control(Control::LibrarySharing))
                .missing(FORM)
                .learn(PAGE, "sharing"),
        ],
    }
};

/// Highlights: the source videos, then one source in the order its form
/// shows it (#705), and the tabs with its highlights (#707) and its
/// transcript (#706).
pub const HIGHLIGHTS: Tour = {
    const AT: Destination = Destination::Highlights;
    const PAGE: &str = "highlights";
    const FORM: WhenMissing = WhenMissing::LightPart(TourAnchor::Inspector);
    Tour {
        id: TourId::Highlights,
        version: 9,
        place: Some(TourPlace::Screen(AT)),
        steps: &[
            on(AT, "list", TourAnchor::Collection).learn(PAGE, "sources"),
            on(AT, "file", control(Control::SourceFile))
                .missing(FORM)
                .learn(PAGE, "file"),
            on(AT, "credit", control(Control::SourceCredit))
                .missing(FORM)
                .learn(PAGE, "credit"),
            on(AT, "transcript", control(Control::SourceTabs))
                .missing(FORM)
                .learn(PAGE, "reading"),
            on(AT, "find", control(Control::SourceFind))
                .missing(FORM)
                .learn(PAGE, "find"),
            on(AT, "batch", control(Control::SourceBatch))
                .missing(FORM)
                .learn(PAGE, "batch"),
            on(AT, "posting", control(Control::SourcePosting))
                .missing(FORM)
                .learn(PAGE, "posting"),
        ],
    }
};

/// Styles: the two parts, the list, then a learned style tab by tab
/// (#461): its text (name, render line, sections) and the Save bar under
/// it, its reference videos, its use and sharing; then where a style is
/// put to use. The screen opens the tab that holds the lit control.
pub const STYLES: Tour = {
    const AT: Destination = Destination::Styles;
    const PAGE: &str = "styles";
    const FORM: WhenMissing = WhenMissing::LightPart(TourAnchor::Inspector);
    Tour {
        id: TourId::Styles,
        version: 10,
        place: Some(TourPlace::Screen(AT)),
        steps: &[
            on(AT, "parts", control(Control::StylesParts)).learn(PAGE, "parts"),
            on(AT, "list", TourAnchor::Collection).learn(PAGE, "learned"),
            on(AT, "sections", control(Control::StyleSections))
                .missing(FORM)
                .learn(PAGE, "sections"),
            on(AT, "actions", control(Control::StyleActions))
                .missing(FORM)
                .learn(PAGE, "names"),
            on(AT, "reference", control(Control::StyleReferenceVideos))
                .missing(FORM)
                .learn(PAGE, "reference-videos"),
            on(AT, "sharing", control(Control::LibrarySharing))
                .missing(FORM)
                .learn(PAGE, "sharing"),
            on(AT, "use", TourAnchor::NavPlace(Destination::Channels)).learn(PAGE, "in-use"),
        ],
    }
};

/// Products: the library, a product's brief and facts, whose it is,
/// keeping the library tidy, and its pictures and logo, in the order the
/// form shows them.
pub const PRODUCTS: Tour = {
    const AT: Destination = Destination::Products;
    const PAGE: &str = "products";
    const FORM: WhenMissing = WhenMissing::LightPart(TourAnchor::Inspector);
    Tour {
        id: TourId::Products,
        version: 6,
        place: Some(TourPlace::Screen(AT)),
        steps: &[
            on(AT, "library", TourAnchor::Collection).learn(PAGE, "library"),
            on(AT, "brief", control(Control::ProductBrief))
                .missing(FORM)
                .learn(PAGE, "brief"),
            on(AT, "facts", control(Control::ProductFacts))
                .missing(FORM)
                .learn(PAGE, "facts"),
            on(AT, "owner", control(Control::ProductOwnership))
                .missing(FORM)
                .learn(PAGE, "owner"),
            on(AT, "actions", control(Control::ProductActions))
                .missing(FORM)
                .learn(PAGE, "archive"),
            on(AT, "pictures", control(Control::ProductPictures))
                .missing(FORM)
                .learn(PAGE, "pictures"),
            // On a photo; else the images, where one is added.
            on(AT, "cutout", control(Control::ProductCutOut))
                .missing(WhenMissing::LightPart(control(Control::ProductPictures)))
                .learn(PAGE, "cutout"),
        ],
    }
};

/// Products, part two: a product's sheet, the ways to fill it and its
/// claims. Offered once part one is completed or dismissed. The screen
/// shows the Sheet tab while a step is about it.
pub const PRODUCT_SHEET: Tour = {
    const AT: Destination = Destination::Products;
    const PAGE: &str = "products";
    const FORM: WhenMissing = WhenMissing::LightPart(TourAnchor::Inspector);
    Tour {
        id: TourId::ProductSheet,
        version: 1,
        place: Some(TourPlace::Screen(AT)),
        steps: &[
            on(AT, "sheet", control(Control::ProductSheet))
                .missing(FORM)
                .learn(PAGE, "sheet"),
            // Shown for a saved product; else the form, which says to
            // save it first.
            on(AT, "research", control(Control::ProductResearch))
                .missing(FORM)
                .learn(PAGE, "research"),
            // Shown once the product has a sheet.
            on(AT, "claims", control(Control::ProductClaims))
                .missing(FORM)
                .learn(PAGE, "claims"),
        ],
    }
};

/// Products, part three: a product's ad angles. Offered once the first
/// two parts are completed or dismissed. The screen shows the Ad angles
/// tab while a step is about it.
pub const PRODUCT_ANGLES: Tour = {
    const AT: Destination = Destination::Products;
    const PAGE: &str = "products";
    const FORM: WhenMissing = WhenMissing::LightPart(TourAnchor::Inspector);
    Tour {
        id: TourId::ProductAngles,
        version: 2,
        place: Some(TourPlace::Screen(AT)),
        steps: &[
            // Shown for a saved product; else the form, which says to
            // save it first.
            on(AT, "angles", control(Control::ProductAngles))
                .missing(FORM)
                .learn(PAGE, "angles"),
            // Shown once the channel has an angle.
            on(AT, "ranking", control(Control::ProductAngleReview))
                .missing(FORM)
                .learn(PAGE, "angle-review"),
            on(AT, "review", control(Control::ProductAngleActions))
                .missing(FORM)
                .learn(PAGE, "angle-review"),
        ],
    }
};

/// Templates: the kinds, their versions, instructions and prompt,
/// variables, saving a version and Bardo's default.
pub const TEMPLATES: Tour = {
    const AT: Destination = Destination::Templates;
    const PAGE: &str = "templates";
    const EDITOR: WhenMissing = WhenMissing::LightPart(TourAnchor::Inspector);
    Tour {
        id: TourId::Templates,
        version: 4,
        place: Some(TourPlace::Screen(AT)),
        steps: &[
            on(AT, "kinds", TourAnchor::Collection).learn(PAGE, "kinds"),
            // Only on a project's entry: the Global library's tab edits the
            // global templates.
            on(AT, "source", control(Control::TemplateSource))
                .missing(WhenMissing::Skip)
                .learn(PAGE, "project"),
            on(AT, "versions", control(Control::TemplateVersions))
                .missing(EDITOR)
                .learn(PAGE, "versions"),
            on(AT, "fields", control(Control::TemplateFields))
                .missing(EDITOR)
                .learn(PAGE, "fields"),
            on(AT, "variables", control(Control::TemplateVariables))
                .missing(EDITOR)
                .learn(PAGE, "variables"),
            on(AT, "save", control(Control::TemplateActions))
                .missing(EDITOR)
                .learn(PAGE, "save"),
            // Only on a project's entry, like the source.
            on(AT, "sharing", control(Control::LibrarySharing))
                .missing(WhenMissing::Skip)
                .learn(PAGE, "sharing"),
        ],
    }
};

/// The editor, part one: the preview and playback, the tracks, cutting,
/// transitions, snapping, the published video's retention and undo.
/// Starting it pauses playback; its steps only explain, so the cut and its
/// undo history stay as they were.
pub const EDITOR: Tour = {
    const AT: Stage = Stage::Edit;
    const PAGE: &str = "editor";
    Tour {
        id: TourId::Editor,
        version: 4,
        place: Some(TourPlace::Stage(AT)),
        steps: &[
            at_stage(AT, "preview", control(Control::EditorPreview)).learn(PAGE, "preview"),
            at_stage(AT, "tracks", control(Control::EditorTracks)).learn(PAGE, "timeline"),
            at_stage(AT, "tools", control(Control::EditorTools)).learn(PAGE, "cuts"),
            at_stage(AT, "transitions", control(Control::EditorTransitions))
                .learn(PAGE, "transitions"),
            at_stage(AT, "snap", control(Control::EditorSnap)).learn(PAGE, "snapping"),
            at_stage(AT, "retention", control(Control::EditorRetention)).learn(PAGE, "retention"),
            at_stage(AT, "undo", control(Control::EditorUndo)).learn(PAGE, "undo"),
        ],
    }
};

/// The editor, part two: the mix, captions, framing, motion on stills,
/// performed clips, cut suggestions and leaving to render, with the pacing check. Offered once part one is
/// completed or dismissed.
pub const EDITOR_MORE: Tour = {
    const AT: Stage = Stage::Edit;
    const PAGE: &str = "editor";
    Tour {
        id: TourId::EditorMore,
        version: 4,
        place: Some(TourPlace::Stage(AT)),
        steps: &[
            at_stage(AT, "mix", control(Control::EditorMix)).learn(PAGE, "mix"),
            at_stage(AT, "captions", control(Control::EditorCaptions)).learn(PAGE, "captions"),
            at_stage(AT, "framing", control(Control::EditorAspect)).learn(PAGE, "framing"),
            // Shown with a still selected, scrolled into view; else the
            // editor's inspector, which says to select a clip.
            at_stage(AT, "motion", control(Control::EditorMotion))
                .missing(WhenMissing::LightPart(TourAnchor::Inspector))
                .learn(PAGE, "motion"),
            // Shown with a performed clip selected; else the inspector.
            at_stage(AT, "performed", control(Control::EditorPerformed))
                .missing(WhenMissing::LightPart(TourAnchor::Inspector))
                .learn(PAGE, "performed"),
            at_stage(AT, "suggestions", control(Control::EditorSuggestions))
                .learn(PAGE, "suggestions"),
            // Hidden while the cut is empty.
            at_stage(AT, "render", control(Control::EditorRender))
                .missing(WhenMissing::Skip)
                .learn(PAGE, "render"),
        ],
    }
};

/// Render: the review's figures, the targets, what blocks and what warns,
/// rendering, and the last file.
pub const RENDER: Tour = {
    const AT: Stage = Stage::Render;
    const PAGE: &str = "render";
    const TARGET: WhenMissing = WhenMissing::LightPart(TourAnchor::Inspector);
    Tour {
        id: TourId::Render,
        version: 3,
        place: Some(TourPlace::Stage(AT)),
        steps: &[
            at_stage(AT, "review", TourAnchor::Summary)
                .missing(WhenMissing::LightPart(TourAnchor::Header))
                .learn(PAGE, "review"),
            at_stage(AT, "targets", TourAnchor::Collection).learn(PAGE, "targets"),
            // No cut yet, or a player that could not be made.
            at_stage(AT, "video", control(Control::RenderVideo))
                .missing(TARGET)
                .learn(PAGE, "video"),
            // Still checking: the target's state stands in for them.
            at_stage(AT, "gates", control(Control::RenderChecks))
                .missing(TARGET)
                .learn(PAGE, "gates"),
            at_stage(AT, "settings", control(Control::RenderSettings))
                .missing(TARGET)
                .learn(PAGE, "settings"),
            at_stage(AT, "render", TourAnchor::Toolbar).learn(PAGE, "render"),
            at_stage(AT, "last", control(Control::RenderLast))
                .missing(TARGET)
                .learn(PAGE, "last"),
        ],
    }
};

/// Channels: the list, a channel's market and narrator, its themes and
/// look, its format and production mode, its video model and captions, its
/// graphics, and its network accounts.
pub const CHANNELS: Tour = {
    const AT: Destination = Destination::Channels;
    const PAGE: &str = "channels";
    const FORM: WhenMissing = WhenMissing::LightPart(TourAnchor::Inspector);
    Tour {
        id: TourId::Channels,
        version: 13,
        place: Some(TourPlace::Screen(AT)),
        steps: &[
            on(AT, "list", TourAnchor::Collection).learn(PAGE, "list"),
            on(AT, "market", control(Control::ChannelMarket))
                .missing(FORM)
                .learn(PAGE, "market"),
            on(AT, "look", control(Control::ChannelLook))
                .missing(FORM)
                .learn(PAGE, "look"),
            on(AT, "format", control(Control::ChannelFormat))
                .missing(FORM)
                .learn(PAGE, "format"),
            on(AT, "defaults", control(Control::ChannelDefaults))
                .missing(FORM)
                .learn(PAGE, "defaults"),
            on(AT, "graphics", control(Control::ChannelGraphics))
                .missing(FORM)
                .learn(PAGE, "graphics"),
            on(AT, "accounts", TourAnchor::NavPlace(Destination::Accounts)).learn(PAGE, "accounts"),
        ],
    }
};

/// Accounts: the channel, its network accounts, their metadata defaults
/// and render presets, connecting one and its states, and adding more.
pub const ACCOUNTS: Tour = {
    const AT: Destination = Destination::Accounts;
    const PAGE: &str = "network-accounts";
    const PANEL: WhenMissing = WhenMissing::LightPart(TourAnchor::Inspector);
    Tour {
        id: TourId::Accounts,
        version: 2,
        place: Some(TourPlace::Screen(AT)),
        steps: &[
            on(AT, "channel", TourAnchor::Collection).learn(PAGE, "channel"),
            on(AT, "accounts", control(Control::AccountCard))
                .missing(PANEL)
                .learn(PAGE, "accounts"),
            on(AT, "metadata", control(Control::AccountEdit))
                .missing(PANEL)
                .learn(PAGE, "metadata"),
            on(AT, "preset", control(Control::AccountPreset))
                .missing(PANEL)
                .learn(PAGE, "preset"),
            // Kick exports only: nothing to connect.
            on(AT, "connect", control(Control::AccountConnection))
                .missing(WhenMissing::Skip)
                .learn(PAGE, "connect"),
            // Every network added already.
            on(AT, "add", control(Control::AccountAdd))
                .missing(WhenMissing::Skip)
                .learn(PAGE, "add"),
        ],
    }
};

/// Settings › Networks: the app credentials each network signs in with,
/// why Bardo ships none, where they are kept, and connecting after.
pub const NETWORKS: Tour = {
    const AT: TourPlace = TourPlace::Settings(SettingsTab::Networks);
    const PAGE: &str = "app-credentials";
    const CARDS: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::Networks,
        version: 5,
        place: Some(AT),
        steps: &[
            TourStep::at("tab", TourAnchor::Content)
                .on(AT)
                .learn(PAGE, "networks"),
            TourStep::at("why", control(Control::CredentialsWhy))
                .on(AT)
                .missing(CARDS)
                .learn(PAGE, "why"),
            TourStep::at("card", control(Control::CredentialsCard))
                .on(AT)
                .missing(CARDS)
                .learn(PAGE, "save"),
            TourStep::at("setup", control(Control::CredentialsSetup))
                .on(AT)
                .missing(CARDS)
                .learn(PAGE, "step-by-step"),
            TourStep::at("audits", control(Control::CredentialsAudits))
                .on(AT)
                .missing(CARDS)
                .learn(PAGE, "audits"),
            TourStep::at("kept", control(Control::CredentialsState))
                .on(AT)
                .missing(CARDS)
                .learn(PAGE, "kept"),
            TourStep::at("connect", TourAnchor::NavPlace(Destination::Accounts))
                .on(AT)
                .learn(PAGE, "connect"),
        ],
    }
};

/// Publish: the networks, what to do next with the picked one's post (the
/// upload review and when it goes, an ad's with its commercial disclosure
/// and acknowledgements) and its link once it is up, its metadata and
/// limits, a long video's YouTube thumbnail and chapters, what every post
/// must say (credits and the synthetic-content disclosure), and export. Its steps only
/// explain: nothing is uploaded, exported or linked.
pub const PUBLISH: Tour = {
    const AT: Stage = Stage::Publish;
    const PAGE: &str = "uploading";
    const NETWORK: WhenMissing = WhenMissing::LightPart(TourAnchor::Inspector);
    Tour {
        id: TourId::Publish,
        version: 10,
        place: Some(TourPlace::Stage(AT)),
        steps: &[
            at_stage(AT, "networks", TourAnchor::Collection).learn(PAGE, "networks"),
            // What to do next, under the network's name (#984): the block, on
            // every network. None to show: the inspector.
            at_stage(AT, "upload", control(Control::PublishUpload))
                .missing(NETWORK)
                .learn(PAGE, "next"),
            // Not exported yet: no link to paste, so the inspector.
            at_stage(AT, "post", control(Control::PublishPost))
                .missing(NETWORK)
                .learn(PAGE, "post"),
            at_stage(AT, "metadata", control(Control::PublishMetadata))
                .missing(NETWORK)
                .learn(PAGE, "metadata"),
            // Another network picked, or a Short: the inspector stands in.
            at_stage(AT, "youtube", control(Control::PublishThumbnail))
                .missing(NETWORK)
                .learn(PAGE, "thumbnail"),
            // Credits and the synthetic-content reminder, what every post
            // must say. No found media or declared import on the render:
            // the upload stands in, whose review says both.
            at_stage(AT, "credits", control(Control::PublishCredits))
                .missing(WhenMissing::LightPart(control(Control::PublishUpload)))
                .learn(PAGE, "credits"),
            at_stage(AT, "export", TourAnchor::Toolbar).learn(PAGE, "export"),
        ],
    }
};

/// The missed posts list: why a post is missed, sending it now, giving it
/// a new time, cancelling it, and deciding later. It runs over the list;
/// started with the list closed, its cards show in the middle.
pub const MISSED: Tour = {
    const AT: TourPlace = TourPlace::Missed;
    const PAGE: &str = "missed-posts";
    const LIST: WhenMissing = WhenMissing::LightPart(TourAnchor::Control(Control::MissedList));
    Tour {
        id: TourId::Missed,
        version: 1,
        place: Some(AT),
        steps: &[
            TourStep::at("list", control(Control::MissedList))
                .on(AT)
                .learn(PAGE, "why"),
            TourStep::at("send", control(Control::MissedSend))
                .on(AT)
                .missing(LIST)
                .learn(PAGE, "send"),
            TourStep::at("new-time", control(Control::MissedNewTime))
                .on(AT)
                .missing(LIST)
                .learn(PAGE, "new-time"),
            TourStep::at("cancel", control(Control::MissedCancel))
                .on(AT)
                .missing(LIST)
                .learn(PAGE, "cancel"),
            TourStep::at("later", control(Control::MissedLater))
                .on(AT)
                .missing(LIST)
                .learn(PAGE, "later"),
        ],
    }
};

/// Costs: the month, what it spent, the budgets and their alerts, the
/// rates and the models without one, and where the money went.
pub const COSTS: Tour = {
    const AT: Destination = Destination::Costs;
    const PAGE: &str = "costs";
    // The tab not shown (Bancada shows one at a time): its figure up top.
    const FIGURE: WhenMissing = WhenMissing::LightPart(TourAnchor::Summary);
    Tour {
        id: TourId::Costs,
        version: 3,
        place: Some(TourPlace::Screen(AT)),
        steps: &[
            on(AT, "month", control(Control::CostsMonth)).learn(PAGE, "month"),
            on(AT, "spent", TourAnchor::Summary).learn(PAGE, "spent"),
            on(AT, "budgets", control(Control::CostsBudgets))
                .missing(FIGURE)
                .learn(PAGE, "budgets"),
            on(AT, "rates", control(Control::CostsRates))
                .missing(FIGURE)
                .learn(PAGE, "rates"),
            // A month with no spend: the card says it in the middle.
            on(AT, "channels", control(Control::CostsChannels)).learn(PAGE, "channels"),
            on(AT, "videos", control(Control::CostsVideos))
                .missing(WhenMissing::Skip)
                .learn(PAGE, "videos"),
            on(AT, "projects", control(Control::CostsProjects))
                .missing(WhenMissing::Skip)
                .learn(PAGE, "projects"),
        ],
    }
};

/// Jobs: the panel beside any screen, a job's progress, cancelling,
/// retrying, and picking up after Bardo closes. Its steps only explain:
/// nothing is cancelled or retried.
pub const JOBS: Tour = {
    const AT: Destination = Destination::Jobs;
    const PAGE: &str = "jobs";
    const PANEL: WhenMissing = WhenMissing::LightPart(TourAnchor::Control(Control::JobsPanel));
    Tour {
        id: TourId::Jobs,
        version: 3,
        place: Some(TourPlace::Screen(AT)),
        steps: &[
            on(AT, "panel", control(Control::JobsPanel)).learn(PAGE, "panel"),
            on(AT, "filter", control(Control::JobsFilter))
                .missing(PANEL)
                .learn(PAGE, "filter"),
            on(AT, "progress", control(Control::JobProgress))
                .missing(PANEL)
                .learn(PAGE, "progress"),
            on(AT, "cancel", control(Control::JobCancel))
                .missing(PANEL)
                .learn(PAGE, "cancel"),
            on(AT, "retry", control(Control::JobRetry))
                .missing(PANEL)
                .learn(PAGE, "retry"),
            on(AT, "restart", control(Control::JobsPanel)).learn(PAGE, "restart"),
        ],
    }
};

/// Settings › Keys and plans: the list of places, where the keys are kept,
/// a key's row, which opens for its Step by step and its test, and the
/// plans.
pub const KEYS: Tour = {
    const AT: TourPlace = TourPlace::Settings(SettingsTab::Keys);
    const PAGE: &str = "api-keys";
    const CARD: WhenMissing = WhenMissing::LightPart(TourAnchor::Control(Control::KeyCard));
    Tour {
        id: TourId::Keys,
        version: 9,
        place: Some(AT),
        steps: &[
            // In a narrow window the list shows in place of the keys while
            // this step is on.
            TourStep::at("tab", TourAnchor::Collection)
                .on(AT)
                .missing(WhenMissing::LightPart(TourAnchor::Content))
                .learn(PAGE, "providers"),
            TourStep::at("kept", control(Control::KeysKept))
                .on(AT)
                .missing(WhenMissing::LightPart(TourAnchor::Content))
                .learn(PAGE, "where-kept"),
            TourStep::at("card", control(Control::KeyCard))
                .on(AT)
                .missing(WhenMissing::LightPart(TourAnchor::Content))
                .learn(PAGE, "providers"),
            TourStep::at("setup", control(Control::KeySetup))
                .on(AT)
                .missing(CARD)
                .learn(PAGE, "step-by-step"),
            TourStep::at("test", control(Control::KeyTest))
                .on(AT)
                .missing(CARD)
                .learn(PAGE, "testing"),
            // Every plan in one step: the Claude plan's row is always
            // there; the Higgsfield plan's sits above it. The step that
            // also names the ChatGPT plan comes only with that route on.
            if crate::CHATGPT_PLAN_ROUTE_ON {
                TourStep::at("plan-chatgpt", control(Control::ClaudePlanCard))
                    .on(AT)
                    .missing(WhenMissing::LightPart(TourAnchor::Content))
                    .learn(PAGE, "plans")
            } else {
                TourStep::at("plan", control(Control::ClaudePlanCard))
                    .on(AT)
                    .missing(WhenMissing::LightPart(TourAnchor::Content))
                    .learn(PAGE, "plans")
            },
        ],
    }
};

/// Settings › Who does the work: who writes, checks, researches, draws and
/// ranks, and which way Claude's text is paid. The other choices of the
/// place are named by pointers on their own.
pub const WORK_SETTINGS: Tour = {
    const AT: TourPlace = TourPlace::Settings(SettingsTab::Work);
    const PAGE: &str = "ai-providers";
    const PLACE: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::WorkSettings,
        version: 1,
        place: Some(AT),
        steps: &[
            TourStep::at("text", control(Control::TextProvider))
                .on(AT)
                .missing(PLACE)
                .learn(PAGE, "text"),
            TourStep::at("checks", control(Control::AiChecks))
                .on(AT)
                .missing(PLACE)
                .learn(PAGE, "checks"),
            TourStep::at("research", control(Control::ResearchProvider))
                .on(AT)
                .missing(PLACE)
                .learn(PAGE, "research"),
            TourStep::at("engine", control(Control::DecisionEngine))
                .on(AT)
                .missing(PLACE)
                .learn(PAGE, "decision-engine"),
            TourStep::at("pictures", control(Control::PictureModel))
                .on(AT)
                .missing(PLACE)
                .learn(PAGE, "pictures"),
            TourStep::at("route", control(Control::ClaudeRoute))
                .on(AT)
                .missing(PLACE)
                .learn(PAGE, "routes"),
        ],
    }
};

/// Settings › Appearance: the interface style, the mode, the themes, the
/// accent and the density (whose step names the interface size beside it).
/// The other choices of the place, the interface size among them, are
/// named by pointers on their own.
pub const APPEARANCE: Tour = {
    const AT: TourPlace = TourPlace::Settings(SettingsTab::Appearance);
    const PAGE: &str = "settings";
    const TAB: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::Appearance,
        version: 6,
        place: Some(AT),
        steps: &[
            TourStep::at("tab", TourAnchor::Collection)
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "tabs"),
            TourStep::at("style", control(Control::AppearanceStyle))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "interface-style"),
            TourStep::at("follow", control(Control::AppearanceFollow))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "follow"),
            TourStep::at("theme", control(Control::AppearanceTheme))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "theme"),
            TourStep::at("accent", control(Control::AppearanceAccent))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "accent"),
            TourStep::at("density", control(Control::AppearanceDensity))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "density"),
        ],
    }
};

/// Settings › Language and help: Bardo's own language, which model answers
/// *Ask Bardo*, and the "new" mark on screens' tours.
pub const LANGUAGE_SETTINGS: Tour = {
    const AT: TourPlace = TourPlace::Settings(SettingsTab::Language);
    const PAGE: &str = "language-and-help";
    const PLACE: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::LanguageSettings,
        version: 1,
        place: Some(AT),
        steps: &[
            TourStep::at("language", control(Control::AppearanceLanguage))
                .on(AT)
                .missing(PLACE)
                .learn(PAGE, "language"),
            TourStep::at("help-model", control(Control::AppearanceHelpModel))
                .on(AT)
                .missing(PLACE)
                .learn(PAGE, "help-model"),
            TourStep::at("tours", control(Control::AppearanceTours))
                .on(AT)
                .missing(PLACE)
                .learn(PAGE, "tours"),
        ],
    }
};

/// Settings › Metrics: syncing on start, and where the numbers show.
pub const METRICS_SYNC: Tour = {
    const AT: TourPlace = TourPlace::Settings(SettingsTab::Metrics);
    const PAGE: &str = "metrics-sync";
    Tour {
        id: TourId::MetricsSync,
        version: 2,
        place: Some(AT),
        steps: &[
            TourStep::at("tab", TourAnchor::Content)
                .on(AT)
                .learn(PAGE, "what"),
            TourStep::at("on-start", control(Control::MetricsSync))
                .on(AT)
                .missing(WhenMissing::LightPart(TourAnchor::Content))
                .learn(PAGE, "on-start"),
            TourStep::at("where", TourAnchor::NavPlace(Destination::Performance))
                .on(AT)
                .learn(PAGE, "where"),
        ],
    }
};

/// Settings › Publishing: the background agent, what it sends and when it
/// can.
pub const BACKGROUND_AGENT: Tour = {
    const AT: TourPlace = TourPlace::Settings(SettingsTab::Publishing);
    const PAGE: &str = "background-agent";
    const TAB: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::BackgroundAgent,
        version: 2,
        place: Some(AT),
        steps: &[
            TourStep::at("tab", TourAnchor::Content)
                .on(AT)
                .learn(PAGE, "what"),
            TourStep::at("switch", control(Control::AgentSwitch))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "turn-on"),
            TourStep::at("status", control(Control::AgentStatus))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "status"),
            TourStep::at("limits", TourAnchor::Content)
                .on(AT)
                .learn(PAGE, "limits"),
        ],
    }
};

/// Settings › About: the version, updates, the privacy policy and YouTube,
/// the FFmpeg Bardo ships, the notices and the diagnostics export.
pub const ABOUT: Tour = {
    const AT: TourPlace = TourPlace::Settings(SettingsTab::About);
    const PAGE: &str = "about";
    const TAB: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::About,
        version: 5,
        place: Some(AT),
        steps: &[
            TourStep::at("version", control(Control::AboutVersion))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "version"),
            TourStep::at("updates", control(Control::AboutUpdates))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "updates"),
            TourStep::at("privacy", control(Control::AboutPrivacy))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "privacy"),
            TourStep::at("ffmpeg", control(Control::AboutFfmpeg))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "ffmpeg"),
            TourStep::at("notices", control(Control::AboutNotices))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "notices"),
            TourStep::at("diagnostics", control(Control::AboutDiagnostics))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "diagnostics"),
        ],
    }
};

pub const BACKUP: Tour = {
    const AT: TourPlace = TourPlace::Settings(SettingsTab::Backup);
    const PAGE: &str = "backup";
    const TAB: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::Backup,
        version: 2,
        place: Some(AT),
        steps: &[
            TourStep::at("back_up", control(Control::BackupCreate))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "back-up"),
            TourStep::at("automatic", control(Control::BackupAutomatic))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "automatic"),
            TourStep::at("restore", control(Control::BackupRestore))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "restore"),
            TourStep::at("settings_file", control(Control::BackupSettingsFile))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "settings-file"),
        ],
    }
};

pub const STORAGE: Tour = {
    const AT: TourPlace = TourPlace::Settings(SettingsTab::Storage);
    const PAGE: &str = "storage";
    const TAB: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::Storage,
        version: 1,
        place: Some(AT),
        steps: &[
            TourStep::at("base_folder", control(Control::StorageBaseFolder))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "base-folder"),
            TourStep::at("change", control(Control::StorageChange))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "base-folder"),
            TourStep::at("move", control(Control::StorageMove))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "moving-media"),
        ],
    }
};

/// Dossier, part 2: researching the topic, its open questions, the story
/// bible and the runs, all on the Research tab of a started dossier.
pub const DOSSIER_RESEARCH: Tour = {
    const AT: Stage = Stage::Dossier;
    const PAGE: &str = "dossier";
    const PAGE_PART: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::DossierResearch,
        version: 3,
        place: Some(TourPlace::Stage(AT)),
        steps: &[
            at_stage(AT, "research", control(Control::DossierResearch))
                .missing(PAGE_PART)
                .learn(PAGE, "research"),
            at_stage(AT, "questions", control(Control::DossierQuestions))
                .missing(PAGE_PART)
                .learn(PAGE, "questions"),
            at_stage(AT, "bible", control(Control::DossierBible))
                .missing(PAGE_PART)
                .learn(PAGE, "story-bible"),
            at_stage(AT, "runs", control(Control::DossierRuns))
                .missing(PAGE_PART)
                .learn(PAGE, "runs"),
            // On the Entries tab, once a research wrote some.
            at_stage(AT, "check", control(Control::DossierReview))
                .missing(PAGE_PART)
                .learn(PAGE, "check"),
        ],
    }
};

/// Settings › Dossier: the default research depth, the channels with a
/// depth of their own, what a research sends, the licences of found media
/// (#439) and the media review model (#441).
pub const DOSSIER_SETTINGS: Tour = {
    const AT: TourPlace = TourPlace::Settings(SettingsTab::Dossier);
    const PAGE: &str = "dossier-settings";
    const TAB: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::DossierSettings,
        version: 6,
        place: Some(AT),
        steps: &[
            TourStep::at("depth", control(Control::SettingsResearchDepth))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "research-depth"),
            TourStep::at("channels", control(Control::SettingsDossierChannels))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "channels"),
            TourStep::at("sent", control(Control::SettingsDossierSent))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "sent"),
            TourStep::at("index-leads", control(Control::SettingsIndexLeads))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "index-leads"),
            TourStep::at("licences", control(Control::SettingsLicences))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "licences"),
            TourStep::at("review-model", control(Control::SettingsReviewModel))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "media-review"),
        ],
    }
};

/// Settings › Checks: the reuse notice, the limits of excerpts (#479), the
/// variety notice (#476) and the pacing check (#475).
pub const CHECKS_SETTINGS: Tour = {
    const AT: TourPlace = TourPlace::Settings(SettingsTab::Checks);
    const PAGE: &str = "checks-settings";
    const TAB: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::ChecksSettings,
        version: 1,
        place: Some(AT),
        steps: &[
            TourStep::at("reuse", control(Control::SettingsReuse))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "reuse-threshold"),
            TourStep::at("excerpts", control(Control::SettingsExcerpts))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "excerpts"),
            TourStep::at("variety", control(Control::SettingsVariety))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "variety"),
            TourStep::at("pacing", control(Control::SettingsPacing))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "pacing"),
        ],
    }
};

/// Dossier, part 3: the Media tab's bar (media terms, bank search and
/// media review, #440, #441), the candidates' cards, and the sections
/// under them: the declared imports, the footage imported in the editor
/// (#439) and the credits on screen (#442). Laid out in #460.
pub const DOSSIER_MEDIA: Tour = {
    const AT: Stage = Stage::Dossier;
    const PAGE: &str = "dossier";
    const PAGE_PART: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::DossierMedia,
        version: 5,
        place: Some(TourPlace::Stage(AT)),
        steps: &[
            // The media terms sit right above the search they feed, in the
            // same bar.
            at_stage(AT, "search", control(Control::DossierBankSearch))
                .missing(PAGE_PART)
                .learn(PAGE, "media-pool"),
            at_stage(AT, "review", control(Control::DossierMediaReview))
                .missing(PAGE_PART)
                .learn(PAGE, "media-review"),
            at_stage(AT, "pool", control(Control::DossierPool))
                .missing(PAGE_PART)
                .learn(PAGE, "choosing"),
            at_stage(AT, "declare", control(Control::DossierDeclare))
                .missing(PAGE_PART)
                .learn(PAGE, "declared-imports"),
            at_stage(AT, "declared", control(Control::DossierDeclared))
                .missing(PAGE_PART)
                .learn(PAGE, "basis"),
            at_stage(AT, "own-footage", control(Control::DossierOwnFootage))
                .missing(PAGE_PART)
                .learn(PAGE, "own-footage"),
            at_stage(
                AT,
                "credits-on-screen",
                control(Control::DossierCreditsOnScreen),
            )
            .missing(PAGE_PART)
            .learn(PAGE, "credits-on-screen"),
        ],
    }
};

/// Settings › Media banks: the banks, their keys and what a search sends
/// (#440).
pub const MEDIA_BANKS: Tour = {
    const AT: TourPlace = TourPlace::Settings(SettingsTab::MediaBanks);
    const PAGE: &str = "media-banks";
    const TAB: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::MediaBanks,
        version: 2,
        place: Some(AT),
        steps: &[
            TourStep::at("banks", control(Control::SettingsMediaBanks))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "banks"),
            TourStep::at("key", control(Control::SettingsBankKey))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "keys"),
            TourStep::at("custom", control(Control::SettingsCustomBanks))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "custom"),
            TourStep::at("sent", control(Control::SettingsBankSent))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "sent"),
        ],
    }
};

/// Settings › Motion guides: the renderers and the default one (#624).
pub const MOTION_GUIDE_SETTINGS: Tour = {
    const AT: TourPlace = TourPlace::Settings(SettingsTab::MotionGuides);
    const PAGE: &str = "motion-guide-settings";
    const TAB: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::MotionGuideSettings,
        version: 1,
        place: Some(AT),
        steps: &[
            TourStep::at("rust", control(Control::SettingsGuideRust))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "renderers"),
            TourStep::at("cpp", control(Control::SettingsGuideCpp))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "renderers"),
            TourStep::at("default", control(Control::SettingsGuideDefault))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "default"),
        ],
    }
};

/// Settings › Custom scenes: the browsers that film (#742).
pub const CUSTOM_SCENE_SETTINGS: Tour = {
    const AT: TourPlace = TourPlace::Settings(SettingsTab::CustomScenes);
    const PAGE: &str = "custom-scene-settings";
    const TAB: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::CustomSceneSettings,
        version: 1,
        place: Some(AT),
        steps: &[
            TourStep::at("found", control(Control::SettingsBrowserFound))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "browsers"),
            TourStep::at("test", control(Control::SettingsBrowserTest))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "test"),
            TourStep::at("choice", control(Control::SettingsBrowserChoice))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "choice"),
        ],
    }
};

/// Settings › 3D scenes: Blender, its test and what draws (#734).
pub const THREE_D_SETTINGS: Tour = {
    const AT: TourPlace = TourPlace::Settings(SettingsTab::ThreeD);
    const PAGE: &str = "3d-scene-settings";
    const TAB: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::ThreeDSettings,
        version: 1,
        place: Some(AT),
        steps: &[
            TourStep::at("blender", control(Control::SettingsBlender))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "blender"),
            TourStep::at("test", control(Control::SettingsBlenderTest))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "test"),
            TourStep::at("device", control(Control::SettingsBlenderDevice))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "device"),
        ],
    }
};

pub const PROJECT_KEYS: Tour = {
    const AT: TourPlace = TourPlace::Settings(SettingsTab::Project);
    const PAGE: &str = "project-keys";
    const TAB: WhenMissing = WhenMissing::LightPart(TourAnchor::Content);
    Tour {
        id: TourId::ProjectKeys,
        version: 2,
        place: Some(AT),
        steps: &[
            TourStep::at("kept", control(Control::ProjectKeysKept))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "own-keys"),
            TourStep::at("card", control(Control::ProjectKeyCard))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "own-keys"),
            TourStep::at("budget", control(Control::ProjectKeyBudget))
                .on(AT)
                .missing(TAB)
                .learn(PAGE, "budgets"),
        ],
    }
};

impl Tour {
    /// Every tour Bardo ships.
    pub const ALL: [&'static Tour; 51] = [
        &WELCOME,
        &OVERVIEW,
        &LIBRARY,
        &RESEARCH,
        &THEMES,
        &PERFORMANCE,
        &PROJECTS,
        &DOSSIER,
        &DOSSIER_RESEARCH,
        &BRIEF,
        &HIGHLIGHT,
        &SCRIPT,
        &NARRATION,
        &CAPTURE,
        &SCENES,
        &CLIPS,
        &PERSONAS,
        &WORLD,
        &HIGHLIGHTS,
        &STYLES,
        &PRODUCTS,
        &PRODUCT_SHEET,
        &PRODUCT_ANGLES,
        &TEMPLATES,
        &EDITOR,
        &EDITOR_MORE,
        &RENDER,
        &CHANNELS,
        &ACCOUNTS,
        &NETWORKS,
        &PUBLISH,
        &MISSED,
        &COSTS,
        &JOBS,
        &KEYS,
        &APPEARANCE,
        &WORK_SETTINGS,
        &LANGUAGE_SETTINGS,
        &METRICS_SYNC,
        &BACKGROUND_AGENT,
        &ABOUT,
        &BACKUP,
        &STORAGE,
        &PROJECT_KEYS,
        &DOSSIER_SETTINGS,
        &CHECKS_SETTINGS,
        &DOSSIER_MEDIA,
        &MEDIA_BANKS,
        &MOTION_GUIDE_SETTINGS,
        &CUSTOM_SCENE_SETTINGS,
        &THREE_D_SETTINGS,
    ];

    pub fn get(id: TourId) -> &'static Tour {
        match id {
            TourId::Welcome => &WELCOME,
            TourId::Overview => &OVERVIEW,
            TourId::Library => &LIBRARY,
            TourId::Research => &RESEARCH,
            TourId::Themes => &THEMES,
            TourId::Performance => &PERFORMANCE,
            TourId::Projects => &PROJECTS,
            TourId::Dossier => &DOSSIER,
            TourId::Brief => &BRIEF,
            TourId::Highlight => &HIGHLIGHT,
            TourId::Script => &SCRIPT,
            TourId::Narration => &NARRATION,
            TourId::Capture => &CAPTURE,
            TourId::Scenes => &SCENES,
            TourId::Clips => &CLIPS,
            TourId::Personas => &PERSONAS,
            TourId::World => &WORLD,
            TourId::Highlights => &HIGHLIGHTS,
            TourId::Styles => &STYLES,
            TourId::Products => &PRODUCTS,
            TourId::ProductSheet => &PRODUCT_SHEET,
            TourId::ProductAngles => &PRODUCT_ANGLES,
            TourId::Templates => &TEMPLATES,
            TourId::Editor => &EDITOR,
            TourId::EditorMore => &EDITOR_MORE,
            TourId::Render => &RENDER,
            TourId::Channels => &CHANNELS,
            TourId::Accounts => &ACCOUNTS,
            TourId::Networks => &NETWORKS,
            TourId::Publish => &PUBLISH,
            TourId::Missed => &MISSED,
            TourId::Costs => &COSTS,
            TourId::Jobs => &JOBS,
            TourId::Keys => &KEYS,
            TourId::Appearance => &APPEARANCE,
            TourId::WorkSettings => &WORK_SETTINGS,
            TourId::LanguageSettings => &LANGUAGE_SETTINGS,
            TourId::MetricsSync => &METRICS_SYNC,
            TourId::BackgroundAgent => &BACKGROUND_AGENT,
            TourId::About => &ABOUT,
            TourId::Backup => &BACKUP,
            TourId::Storage => &STORAGE,
            TourId::ProjectKeys => &PROJECT_KEYS,
            TourId::DossierSettings => &DOSSIER_SETTINGS,
            TourId::ChecksSettings => &CHECKS_SETTINGS,
            TourId::DossierResearch => &DOSSIER_RESEARCH,
            TourId::DossierMedia => &DOSSIER_MEDIA,
            TourId::MediaBanks => &MEDIA_BANKS,
            TourId::MotionGuideSettings => &MOTION_GUIDE_SETTINGS,
            TourId::CustomSceneSettings => &CUSTOM_SCENE_SETTINGS,
            TourId::ThreeDSettings => &THREE_D_SETTINGS,
        }
    }

    /// The tour of `place` (a screen, or a stage of a project), if it has
    /// one; the first, for a place with several parts (the editor).
    pub fn of(place: TourPlace) -> Option<&'static Tour> {
        Self::at(place).next()
    }

    /// Every tour of `place`, in order.
    pub fn at(place: TourPlace) -> impl Iterator<Item = &'static Tour> {
        Self::ALL
            .into_iter()
            .filter(move |tour| tour.place == Some(place))
    }

    /// The tour of `screen`, if it has one.
    pub fn of_screen(screen: Destination) -> Option<&'static Tour> {
        Self::of(TourPlace::Screen(screen))
    }

    /// Whether it runs over the missed posts list, which every other tour
    /// waits behind.
    pub fn over_missed_posts(&self) -> bool {
        self.place == Some(TourPlace::Missed)
    }

    pub fn len(&self) -> usize {
        self.steps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }
}

/// What lights up for the current step, given what is on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Lit(TourAnchor),
    /// The card in the middle, nothing lit.
    Center,
    /// The step's component is missing and the step goes: move on with
    /// [`Bardo::tour_step_over`].
    Skip,
}

/// What the UI does after a move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TourMove {
    /// Show the run's current step, opening its place first when it has
    /// one.
    Show(Option<TourPlace>),
    /// The last step was done: the user stays where the tour left them.
    Finished,
    /// The tour was skipped: back to where the user was when it started.
    Left(Destination),
    /// The tour closed with Esc and can be resumed; nothing moves.
    Closed,
}

/// Why a tour cannot start now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TourError {
    /// The missed posts come first: tours wait until their list closes.
    #[error("the missed posts list is open")]
    MissedPostsOpen,
    #[error("there is no tour to resume")]
    NothingToResume,
}

/// The step on screen, as its card shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TourStepView {
    pub tour: TourId,
    /// From 1.
    pub number: usize,
    pub count: usize,
    pub title: Text,
    pub body: Text,
    /// A line under it, where what it says is there to use.
    pub more: Option<Text>,
    pub side: Side,
    pub anchor: Option<TourAnchor>,
    /// Where "Learn more" leads, when the step names a guide section.
    pub guide: Option<GuideRef>,
}

impl TourStepView {
    pub fn is_first(&self) -> bool {
        self.number == 1
    }

    pub fn is_last(&self) -> bool {
        self.number == self.count
    }
}

/// A screen's tour as its "Tour this screen" button shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenTour {
    pub tour: TourId,
    /// The button carries the "new" mark.
    pub new: bool,
}

/// A tour being shown: its step, where the user was when it started, and
/// which way they were going (a missing step is passed over that way).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TourRun {
    tour: &'static Tour,
    step: usize,
    origin: Destination,
    forward: bool,
}

impl TourRun {
    fn new(tour: &'static Tour, step: usize, origin: Destination) -> Self {
        Self {
            tour,
            step: step.min(tour.len().saturating_sub(1)),
            origin,
            forward: true,
        }
    }

    fn current(&self) -> &'static TourStep {
        &self.tour.steps[self.step]
    }

    fn shown(&self) -> TourMove {
        TourMove::Show(self.current().place)
    }

    /// `None` once past the last step.
    fn next(&mut self) -> Option<TourMove> {
        self.forward = true;
        if self.step + 1 >= self.tour.len() {
            return None;
        }
        self.step += 1;
        Some(self.shown())
    }

    /// Stays on the first step.
    fn back(&mut self) -> TourMove {
        self.forward = false;
        self.step = self.step.saturating_sub(1);
        self.shown()
    }

    /// Passes over a step whose component is missing, the way the user was
    /// going; at the first step it turns forward. `None` once past the
    /// last step.
    fn step_over(&mut self) -> Option<TourMove> {
        if !self.forward && self.step > 0 {
            Some(self.back())
        } else {
            self.next()
        }
    }

    fn spot(&self, on_screen: impl Fn(TourAnchor) -> bool) -> Spot {
        let step = self.current();
        let Some(anchor) = step.anchor else {
            return Spot::Center;
        };
        if on_screen(anchor) {
            return Spot::Lit(anchor);
        }
        match step.when_missing {
            WhenMissing::Skip => Spot::Skip,
            WhenMissing::LightPart(part) | WhenMissing::LightOrSkip(part) if on_screen(part) => {
                Spot::Lit(part)
            }
            WhenMissing::LightOrSkip(_) => Spot::Skip,
            WhenMissing::LightPart(_) | WhenMissing::Center => Spot::Center,
        }
    }

    fn view(&self) -> TourStepView {
        let step = self.current();
        TourStepView {
            tour: self.tour.id,
            number: self.step + 1,
            count: self.tour.len(),
            title: Text::TourStepTitle(self.tour.id, step.key),
            body: Text::TourStepBody(self.tour.id, step.key),
            more: None,
            side: step.side,
            anchor: step.anchor,
            guide: step.guide,
        }
    }
}

/// The profile's tour progress and the tour on screen.
pub(crate) struct TourBook {
    owner: ProfileId,
    repository: Box<dyn TourProgressRepository>,
    progress: HashMap<TourId, TourProgress>,
    run: Option<TourRun>,
    /// The pointer on screen (#419), kept beside the tour run.
    pub(crate) pointer: Option<crate::pointers::PointerRun>,
    /// The answer's step the pointer came from (#422).
    pub(crate) pointer_step: Option<crate::pointers::PointerStep>,
    /// The Ask panel while it is open (#423), which follows an answer's
    /// steps with the pointer.
    pub(crate) ask_panel: Option<crate::help::AskPanel>,
    /// The first-run offer was answered (or a tour started) this session.
    offer_answered: bool,
}

impl TourBook {
    /// Reads the profile's progress. Progress is a convenience: when it
    /// cannot be read, every tour starts as never seen and the failure is
    /// logged, rather than Bardo not opening.
    pub(crate) fn load(owner: ProfileId, repository: Box<dyn TourProgressRepository>) -> Self {
        let progress = match repository.tour_progress(owner) {
            Ok(progress) => progress
                .into_iter()
                .map(|progress| (progress.tour, progress))
                .collect(),
            Err(error) => {
                tracing::warn!(%error, "could not read tour progress");
                HashMap::new()
            }
        };
        Self {
            owner,
            repository,
            progress,
            run: None,
            pointer: None,
            pointer_step: None,
            ask_panel: None,
            offer_answered: false,
        }
    }

    /// A tour holds the screen.
    pub(crate) fn running(&self) -> bool {
        self.run.is_some()
    }

    /// Remembers `state` at `step` of `tour`. Progress is a convenience:
    /// when it cannot be saved, the tour goes on and the failure is logged.
    fn record(&mut self, tour: &Tour, state: TourState, step: usize) {
        let progress = TourProgress {
            profile: self.owner,
            tour: tour.id,
            version: tour.version,
            state,
            last_step: u32::try_from(step).unwrap_or(u32::MAX),
            updated_at: bardo_domain::now(),
        };
        if let Err(error) = self.repository.save_tour_progress(&progress) {
            tracing::warn!(%error, tour = tour.id.code(), "could not save tour progress");
        }
        self.progress.insert(tour.id, progress);
    }

    fn record_run(&mut self) {
        if let Some(run) = self.run {
            self.record(run.tour, TourState::InProgress, run.step);
        }
    }
}

impl Bardo {
    /// Whether to ask "Take a 2-minute tour?": the welcome tour was never
    /// started nor turned down for good, and nothing answered it in this
    /// session.
    pub fn tour_offer(&self) -> bool {
        let book = &self.tours;
        !book.offer_answered
            && book.run.is_none()
            && book
                .progress
                .get(&TourId::Welcome)
                .is_none_or(|progress| progress.state == TourState::Offered)
    }

    /// "Not now" (`never` false): asked again next time Bardo opens.
    /// "Don't show again" (`never` true): never asked again; the tour stays
    /// in the Guide menu.
    pub fn decline_tour_offer(&mut self, never: bool) {
        let book = &mut self.tours;
        book.offer_answered = true;
        let state = if never {
            TourState::Dismissed
        } else {
            TourState::Offered
        };
        book.record(&WELCOME, state, 0);
    }

    /// Starts `tour` from its first step; `from` is where Skip returns.
    /// A tour already on screen closes first, keeping its step.
    pub fn start_tour(
        &mut self,
        tour: TourId,
        from: Destination,
        missed_posts_open: bool,
    ) -> Result<TourMove, TourError> {
        self.begin_tour(Tour::get(tour), 0, from, missed_posts_open)
    }

    /// The tour closed midway, if any: "Resume tour" goes back to it.
    /// With several, the one closed last.
    pub fn resumable_tour(&self) -> Option<TourId> {
        let running = self.tours.run.map(|run| run.tour.id);
        self.tours
            .progress
            .values()
            .filter(|progress| {
                progress.state == TourState::InProgress && Some(progress.tour) != running
            })
            .max_by_key(|progress| (progress.updated_at, progress.tour.code()))
            .map(|progress| progress.tour)
    }

    /// Goes back to the step the closed tour was on. A tour whose content
    /// changed since starts over.
    pub fn resume_tour(
        &mut self,
        from: Destination,
        missed_posts_open: bool,
    ) -> Result<TourMove, TourError> {
        let id = self.resumable_tour().ok_or(TourError::NothingToResume)?;
        let tour = Tour::get(id);
        self.begin_tour(tour, self.closed_step(tour), from, missed_posts_open)
    }

    /// Starts `tour`, or takes it back to the step it closed on when it
    /// closed midway: the editor's tour button, where the Guide's menu with
    /// Resume tour is out of reach.
    pub fn continue_tour(
        &mut self,
        tour: TourId,
        from: Destination,
        missed_posts_open: bool,
    ) -> Result<TourMove, TourError> {
        let tour = Tour::get(tour);
        let closed = self
            .tours
            .progress
            .get(&tour.id)
            .is_some_and(|progress| progress.state == TourState::InProgress);
        let step = if closed { self.closed_step(tour) } else { 0 };
        self.begin_tour(tour, step, from, missed_posts_open)
    }

    /// The step `tour` closed on; the first when its content changed since.
    fn closed_step(&self, tour: &Tour) -> usize {
        self.tours
            .progress
            .get(&tour.id)
            .filter(|progress| progress.version == tour.version)
            .map_or(0, |progress| progress.last_step as usize)
    }

    fn begin_tour(
        &mut self,
        tour: &'static Tour,
        step: usize,
        from: Destination,
        missed_posts_open: bool,
    ) -> Result<TourMove, TourError> {
        if missed_posts_open && !tour.over_missed_posts() {
            return Err(TourError::MissedPostsOpen);
        }
        // A tour lights the screens: the new release's notes close (#359),
        // and so does a video's settings popup (#366).
        self.close_update_notes();
        self.close_video_settings();
        let book = &mut self.tours;
        // A tour takes over from a pointer, and from the Ask panel.
        book.pointer = None;
        book.ask_panel = None;
        book.record_run();
        book.offer_answered = true;
        let run = TourRun::new(tour, step, from);
        book.run = Some(run);
        book.record_run();
        Ok(run.shown())
    }

    /// The step on screen; `None` without a tour, or while the missed
    /// posts list is open (the tour waits behind it), unless the tour is
    /// the list's own.
    pub fn tour_step(&self, missed_posts_open: bool) -> Option<TourStepView> {
        self.tours
            .run
            .filter(|run| !missed_posts_open || run.tour.over_missed_posts())
            .map(|run| {
                let mut view = run.view();
                // 3D is only spoken of where a Blender passed its test (#735).
                let of_kinds = view.body == Text::TourStepBody(TourId::Scenes, "composed");
                if of_kinds && self.blender.may_draw().is_ok() {
                    view.more = Some(Text::TourScenesThreeD);
                }
                view
            })
    }

    /// What lights up for the step on screen, given the anchors on screen.
    pub fn tour_spot(&self, on_screen: impl Fn(TourAnchor) -> bool) -> Option<Spot> {
        self.tours.run.map(|run| run.spot(on_screen))
    }

    /// Next, or Finish on the last step.
    pub fn tour_next(&mut self) -> TourMove {
        let book = &mut self.tours;
        let Some(mut run) = book.run else {
            return TourMove::Closed;
        };
        match run.next() {
            Some(moved) => {
                book.run = Some(run);
                book.record_run();
                moved
            }
            None => self.finish_tour(run),
        }
    }

    pub fn tour_back(&mut self) -> TourMove {
        let book = &mut self.tours;
        let Some(mut run) = book.run else {
            return TourMove::Closed;
        };
        let moved = run.back();
        book.run = Some(run);
        book.record_run();
        moved
    }

    /// Passes over a step whose component is not on screen ([`Spot::Skip`]).
    pub fn tour_step_over(&mut self) -> TourMove {
        let book = &mut self.tours;
        let Some(mut run) = book.run else {
            return TourMove::Closed;
        };
        match run.step_over() {
            Some(moved) => {
                book.run = Some(run);
                book.record_run();
                moved
            }
            None => self.finish_tour(run),
        }
    }

    fn finish_tour(&mut self, run: TourRun) -> TourMove {
        let book = &mut self.tours;
        book.run = None;
        book.record(run.tour, TourState::Completed, run.step);
        TourMove::Finished
    }

    /// Skip: the tour ends for good (no "Resume tour") and the user goes
    /// back to where they were.
    pub fn tour_skip(&mut self) -> TourMove {
        let book = &mut self.tours;
        let Some(run) = book.run.take() else {
            return TourMove::Closed;
        };
        book.record(run.tour, TourState::Dismissed, run.step);
        TourMove::Left(run.origin)
    }

    /// Esc: the tour closes and keeps its step for "Resume tour".
    pub fn tour_close(&mut self) -> TourMove {
        let book = &mut self.tours;
        if let Some(run) = book.run.take() {
            book.record(run.tour, TourState::InProgress, run.step);
        }
        TourMove::Closed
    }

    /// Whether `tour` reads as new: never started (only offered at most),
    /// or its content changed since the user last saw it.
    pub fn tour_is_new(&self, tour: TourId) -> bool {
        self.tours.progress.get(&tour).is_none_or(|progress| {
            progress.state == TourState::Offered || progress.version < Tour::get(tour).version
        })
    }

    /// The tour `screen` offers ("Tour this screen"), when it has one and
    /// something to show (`has_content`: research results, ideas,
    /// publications). A screen with nothing yet offers none: its empty
    /// state says what to do. The button is marked new while the tour,
    /// at its current content, was neither completed nor dismissed, unless
    /// the profile turned the mark off.
    pub fn screen_tour(&self, screen: Destination, has_content: bool) -> Option<ScreenTour> {
        self.place_tour(TourPlace::Screen(screen), has_content)
    }

    /// The tour `stage` of the open project offers ("Tour this stage"),
    /// under the same rules as a screen's: only once the stage has made
    /// something (a script, a narration, scenes, a clip, a cut).
    pub fn stage_tour(&self, stage: Stage, has_content: bool) -> Option<ScreenTour> {
        self.place_tour(TourPlace::Stage(stage), has_content)
    }

    /// The tour `place` offers (a Settings tab's, the missed posts list's),
    /// under the same rules as a screen's. A place with several tours (the
    /// editor's two parts) offers the first one the user has not completed
    /// nor dismissed, else the first again.
    pub fn place_tour(&self, place: TourPlace, has_content: bool) -> Option<ScreenTour> {
        if !has_content {
            return None;
        }
        let first = Tour::of(place)?;
        let open = Tour::at(place).find(|tour| !self.tour_done(tour));
        Some(ScreenTour {
            tour: open.unwrap_or(first).id,
            new: self.profile.offer_screen_tours && open.is_some(),
        })
    }

    /// Whether `tour`, at its current content, was completed or dismissed.
    fn tour_done(&self, tour: &Tour) -> bool {
        self.tours.progress.get(&tour.id).is_some_and(|progress| {
            progress.version >= tour.version
                && matches!(progress.state, TourState::Completed | TourState::Dismissed)
        })
    }

    /// Whether "Tour this screen" is marked new on screens whose tour the
    /// user has not taken ("Offer tours on new screens").
    pub fn offers_screen_tours(&self) -> bool {
        self.profile.offer_screen_tours
    }

    /// Turns the "new" mark on screens' tours on or off and remembers it.
    /// On failure the current setting stays.
    pub fn set_offer_screen_tours(&mut self, on: bool) -> Result<(), AppError> {
        if on == self.profile.offer_screen_tours {
            return Ok(());
        }
        let updated = UserProfile {
            offer_screen_tours: on,
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        Ok(())
    }

    /// "Reset tours": every tour reads as never seen, and the welcome offer
    /// comes back at once.
    pub fn reset_tours(&mut self) -> Result<(), AppError> {
        let book = &mut self.tours;
        book.repository.reset_tour_progress(book.owner)?;
        book.progress.clear();
        book.run = None;
        book.pointer = None;
        book.offer_answered = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::Arc;
    use std::time::SystemTime;

    use bardo_domain::RepositoryError;
    use bardo_storage::Database;

    use super::*;
    use crate::{Catalog, Repositories, testing};

    /// Keeps progress in memory, shared with the test, and can fail.
    #[derive(Clone, Default)]
    struct FakeProgress {
        rows: Rc<RefCell<Vec<TourProgress>>>,
        fail: Rc<RefCell<bool>>,
    }

    impl FakeProgress {
        fn state(&self, tour: TourId) -> Option<(TourState, u32)> {
            self.rows
                .borrow()
                .iter()
                .find(|row| row.tour == tour)
                .map(|row| (row.state, row.last_step))
        }
    }

    impl TourProgressRepository for FakeProgress {
        fn tour_progress(&self, _: ProfileId) -> Result<Vec<TourProgress>, RepositoryError> {
            if *self.fail.borrow() {
                return Err(RepositoryError(std::io::Error::other("unreadable").into()));
            }
            Ok(self.rows.borrow().clone())
        }

        fn save_tour_progress(&self, progress: &TourProgress) -> Result<(), RepositoryError> {
            if *self.fail.borrow() {
                return Err(RepositoryError(std::io::Error::other("disk full").into()));
            }
            let mut rows = self.rows.borrow_mut();
            rows.retain(|row| row.tour != progress.tour);
            rows.push(progress.clone());
            Ok(())
        }

        fn reset_tour_progress(&self, _: ProfileId) -> Result<(), RepositoryError> {
            self.rows.borrow_mut().clear();
            Ok(())
        }
    }

    fn start(progress: &FakeProgress) -> Bardo {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let repositories = Repositories {
            tours: Box::new(progress.clone()),
            ..Repositories::shared(db, Arc::new(bardo_storage::MemorySecretStore::default()))
        };
        Bardo::start(repositories, testing::providers(), Some("en-US")).unwrap()
    }

    fn at(app: &Bardo) -> usize {
        app.tour_step(false).map_or(0, |step| step.number)
    }

    // A tour with every kind of step, for the run's rules.
    const LIT: TourStep = TourStep::at("lit", TourAnchor::Header);
    const PLACED: TourStep = TourStep {
        place: Some(TourPlace::Screen(Destination::Research)),
        ..TourStep::at("placed", TourAnchor::Collection)
    };
    const SKIPPED: TourStep = TourStep {
        when_missing: WhenMissing::Skip,
        ..TourStep::at("skipped", TourAnchor::Toolbar)
    };
    const PART: TourStep = TourStep {
        when_missing: WhenMissing::LightPart(TourAnchor::Inspector),
        ..TourStep::at("part", TourAnchor::NavPlace(Destination::Costs))
    };
    static SAMPLE: Tour = Tour {
        id: TourId::Welcome,
        version: 1,
        place: None,
        steps: &[LIT, SKIPPED, PLACED, PART],
    };

    #[test]
    fn next_walks_the_steps_and_finishes_after_the_last() {
        let mut run = TourRun::new(&SAMPLE, 0, Destination::Videos);
        assert_eq!(run.next(), Some(TourMove::Show(None)));
        assert_eq!(
            run.next(),
            Some(TourMove::Show(Some(TourPlace::Screen(
                Destination::Research
            ))))
        );
        assert_eq!(run.next(), Some(TourMove::Show(None)));
        assert_eq!(run.next(), None);
        assert_eq!(run.step, 3);
    }

    #[test]
    fn back_stays_on_the_first_step() {
        let mut run = TourRun::new(&SAMPLE, 1, Destination::Videos);
        run.back();
        assert_eq!(run.step, 0);
        run.back();
        assert_eq!(run.step, 0);
    }

    #[test]
    fn a_missing_step_is_passed_over_the_way_the_user_was_going() {
        let mut run = TourRun::new(&SAMPLE, 0, Destination::Videos);
        run.next();
        assert_eq!(run.spot(|_| false), Spot::Skip);
        run.step_over();
        assert_eq!(run.step, 2, "forward");

        run.back();
        assert_eq!(run.step, 1);
        run.step_over();
        assert_eq!(run.step, 0, "backward");
    }

    #[test]
    fn a_missing_first_step_turns_forward() {
        static FIRST_MISSING: Tour = Tour {
            id: TourId::Welcome,
            version: 1,
            place: None,
            steps: &[SKIPPED, LIT],
        };
        let mut run = TourRun::new(&FIRST_MISSING, 1, Destination::Videos);
        run.back();
        assert_eq!(run.step_over(), Some(TourMove::Show(None)));
        assert_eq!(run.step, 1);
    }

    #[test]
    fn a_missing_last_step_finishes() {
        static LAST_MISSING: Tour = Tour {
            id: TourId::Welcome,
            version: 1,
            place: None,
            steps: &[LIT, SKIPPED],
        };
        let mut run = TourRun::new(&LAST_MISSING, 1, Destination::Videos);
        assert_eq!(run.step_over(), None);
    }

    #[test]
    fn a_missing_component_lights_its_part_or_centers_the_card() {
        let mut run = TourRun::new(&SAMPLE, 3, Destination::Videos);
        assert_eq!(
            run.spot(|anchor| anchor == TourAnchor::NavPlace(Destination::Costs)),
            Spot::Lit(TourAnchor::NavPlace(Destination::Costs))
        );
        assert_eq!(
            run.spot(|anchor| anchor == TourAnchor::Inspector),
            Spot::Lit(TourAnchor::Inspector)
        );
        assert_eq!(run.spot(|_| false), Spot::Center);

        run.step = 0;
        assert_eq!(run.spot(|_| false), Spot::Center, "the default");
        run.step = 2;
        assert_eq!(run.spot(|_| true), Spot::Lit(TourAnchor::Collection));
    }

    #[test]
    fn the_script_checks_step_lights_whichever_check_is_there_or_is_passed_over() {
        let check = TourAnchor::Control(Control::ScriptCheck);
        let claims = TourAnchor::Control(Control::ScriptClaims);
        let mut run = TourRun::new(&SCRIPT, 1, Destination::Videos);
        run.step = SCRIPT
            .steps
            .iter()
            .position(|step| step.key == "claims")
            .unwrap();
        assert_eq!(run.spot(|anchor| anchor == check), Spot::Lit(check));
        assert_eq!(run.spot(|anchor| anchor == claims), Spot::Lit(claims));
        assert_eq!(run.spot(|_| false), Spot::Skip, "no script yet");
    }

    #[test]
    fn the_welcome_tour_has_ten_steps_over_the_title_bar_the_navigation_and_the_header() {
        assert_eq!(WELCOME.len(), 10);
        assert_eq!(WELCOME.steps[0].anchor, None, "a welcome in the middle");
        // The title bar first: the switcher, then *Search or go to…* (#407).
        assert_eq!(
            WELCOME.steps[2].anchor,
            Some(TourAnchor::Control(Control::SearchField))
        );
        assert_eq!(
            WELCOME.steps[8].anchor,
            Some(TourAnchor::NavPlace(Destination::Guide))
        );
        // It ends on the help button every screen's header has (#399).
        assert_eq!(WELCOME.steps[9].anchor, Some(TourAnchor::Help));
        for step in WELCOME.steps {
            assert_eq!(step.place, None, "{}: opens nothing", step.key);
            assert!(
                matches!(
                    step.anchor,
                    None | Some(
                        TourAnchor::NavGroup(_)
                            | TourAnchor::NavPlace(_)
                            | TourAnchor::Help
                            | TourAnchor::Control(Control::OpenProject | Control::SearchField)
                    )
                ),
                "{}: lights the title bar or the navigation, on every screen",
                step.key
            );
        }
    }

    #[test]
    fn every_step_has_its_texts_in_every_language() {
        for language in bardo_domain::UiLanguage::ALL {
            let catalog = Catalog::load(language);
            for tour in Tour::ALL {
                for step in tour.steps {
                    for text in [
                        Text::TourStepTitle(tour.id, step.key),
                        Text::TourStepBody(tour.id, step.key),
                    ] {
                        assert!(catalog.has(text), "{language:?}: {text:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn step_keys_are_unique_in_a_tour() {
        for tour in Tour::ALL {
            let mut keys: Vec<_> = tour.steps.iter().map(|step| step.key).collect();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), tour.len(), "{:?}", tour.id);
        }
    }

    #[test]
    fn the_first_run_offers_the_welcome_tour() {
        let app = start(&FakeProgress::default());
        assert!(app.tour_offer());
        assert!(app.tour_is_new(TourId::Welcome));
        assert_eq!(app.tour_step(false), None);
    }

    #[test]
    fn not_now_asks_again_next_time() {
        let progress = FakeProgress::default();
        let mut app = start(&progress);
        app.decline_tour_offer(false);
        assert!(!app.tour_offer(), "not again in this session");
        assert_eq!(
            progress.state(TourId::Welcome),
            Some((TourState::Offered, 0))
        );

        let app = start(&progress);
        assert!(app.tour_offer());
        assert!(app.tour_is_new(TourId::Welcome), "offered is not seen");
    }

    #[test]
    fn dont_show_again_is_never_asked_again() {
        let progress = FakeProgress::default();
        start(&progress).decline_tour_offer(true);
        let app = start(&progress);
        assert!(!app.tour_offer());
        assert!(!app.tour_is_new(TourId::Welcome), "seen, so not new");
    }

    #[test]
    fn starting_shows_the_first_step_and_ends_the_offer() {
        let progress = FakeProgress::default();
        let mut app = start(&progress);
        let moved = app
            .start_tour(TourId::Welcome, Destination::Videos, false)
            .unwrap();
        assert_eq!(moved, TourMove::Show(None));
        let step = app.tour_step(false).unwrap();
        assert_eq!((step.number, step.count), (1, 10));
        assert!(step.is_first() && !step.is_last());
        assert_eq!(step.title, Text::TourStepTitle(TourId::Welcome, "intro"));
        assert!(!app.tour_offer());
        assert_eq!(
            progress.state(TourId::Welcome),
            Some((TourState::InProgress, 0))
        );
        assert!(!start(&progress).tour_offer(), "started is answered");
    }

    #[test]
    fn next_and_back_move_and_save_the_step() {
        let progress = FakeProgress::default();
        let mut app = start(&progress);
        app.start_tour(TourId::Welcome, Destination::Videos, false)
            .unwrap();
        app.tour_next();
        app.tour_next();
        assert_eq!(at(&app), 3);
        app.tour_back();
        assert_eq!(at(&app), 2);
        assert_eq!(
            progress.state(TourId::Welcome),
            Some((TourState::InProgress, 1))
        );
    }

    #[test]
    fn finish_completes_the_tour_and_stays_put() {
        let progress = FakeProgress::default();
        let mut app = start(&progress);
        app.start_tour(TourId::Welcome, Destination::Costs, false)
            .unwrap();
        for _ in 1..WELCOME.len() {
            assert!(matches!(app.tour_next(), TourMove::Show(_)));
        }
        assert!(app.tour_step(false).unwrap().is_last());
        assert_eq!(app.tour_next(), TourMove::Finished);
        assert_eq!(app.tour_step(false), None);
        assert_eq!(
            progress.state(TourId::Welcome),
            Some((TourState::Completed, 9))
        );
        assert_eq!(app.resumable_tour(), None);
        assert!(!app.tour_is_new(TourId::Welcome));
    }

    #[test]
    fn skip_goes_back_where_the_user_was_and_ends_the_tour() {
        let progress = FakeProgress::default();
        let mut app = start(&progress);
        app.start_tour(TourId::Welcome, Destination::Themes, false)
            .unwrap();
        app.tour_next();
        assert_eq!(app.tour_skip(), TourMove::Left(Destination::Themes));
        assert_eq!(app.tour_step(false), None);
        assert_eq!(app.resumable_tour(), None);
        assert_eq!(
            progress.state(TourId::Welcome),
            Some((TourState::Dismissed, 1))
        );
    }

    #[test]
    fn esc_keeps_the_step_for_resume_tour() {
        let progress = FakeProgress::default();
        let mut app = start(&progress);
        app.start_tour(TourId::Welcome, Destination::Videos, false)
            .unwrap();
        app.tour_next();
        app.tour_next();
        assert_eq!(app.tour_close(), TourMove::Closed);
        assert_eq!(app.tour_step(false), None);
        assert_eq!(app.resumable_tour(), Some(TourId::Welcome));

        // After a restart too.
        let mut app = start(&progress);
        assert!(!app.tour_offer());
        assert_eq!(app.resumable_tour(), Some(TourId::Welcome));
        app.resume_tour(Destination::Narrators, false).unwrap();
        assert_eq!(at(&app), 3);
        assert_eq!(app.resumable_tour(), None, "it is on screen");
        assert_eq!(app.tour_skip(), TourMove::Left(Destination::Narrators));
    }

    #[test]
    fn resume_tour_goes_back_to_the_tour_closed_last() {
        let progress = FakeProgress::default();
        let mut app = start(&progress);
        app.start_tour(TourId::Welcome, Destination::Videos, false)
            .unwrap();
        app.tour_next();
        assert_eq!(app.tour_close(), TourMove::Closed);
        app.start_tour(TourId::Research, Destination::Research, false)
            .unwrap();
        app.tour_next();
        assert_eq!(app.tour_close(), TourMove::Closed);
        assert_eq!(app.resumable_tour(), Some(TourId::Research));

        app.resume_tour(Destination::Research, false).unwrap();
        assert_eq!(app.resumable_tour(), Some(TourId::Welcome), "the other one");
    }

    #[test]
    fn nothing_to_resume_without_a_closed_tour() {
        let mut app = start(&FakeProgress::default());
        assert_eq!(
            app.resume_tour(Destination::Videos, false),
            Err(TourError::NothingToResume)
        );
    }

    #[test]
    fn a_tour_whose_content_changed_resumes_from_the_start() {
        let progress = FakeProgress::default();
        progress.rows.borrow_mut().push(TourProgress {
            profile: ProfileId::new(),
            tour: TourId::Welcome,
            version: 0,
            state: TourState::InProgress,
            last_step: 5,
            updated_at: SystemTime::UNIX_EPOCH,
        });
        let mut app = start(&progress);
        assert!(app.tour_is_new(TourId::Welcome), "new content");
        assert!(!app.tour_offer(), "it never restarts on its own");
        app.resume_tour(Destination::Videos, false).unwrap();
        assert_eq!(at(&app), 1);
    }

    #[test]
    fn new_content_shows_a_finished_tour_as_new_without_offering_it() {
        let progress = FakeProgress::default();
        progress.rows.borrow_mut().push(TourProgress {
            profile: ProfileId::new(),
            tour: TourId::Welcome,
            version: 0,
            state: TourState::Completed,
            last_step: 7,
            updated_at: SystemTime::UNIX_EPOCH,
        });
        let app = start(&progress);
        assert!(app.tour_is_new(TourId::Welcome));
        assert!(!app.tour_offer());
        assert_eq!(app.tour_step(false), None);
    }

    #[test]
    fn tours_wait_for_the_missed_posts_list() {
        let mut app = start(&FakeProgress::default());
        assert_eq!(
            app.start_tour(TourId::Welcome, Destination::Videos, true),
            Err(TourError::MissedPostsOpen)
        );
        assert_eq!(app.tour_step(false), None);

        app.start_tour(TourId::Welcome, Destination::Videos, false)
            .unwrap();
        app.tour_next();
        assert_eq!(app.tour_step(true), None, "paused behind the list");
        assert_eq!(at(&app), 2, "and back where it was");
    }

    #[test]
    fn starting_another_tour_keeps_the_running_ones_step() {
        let progress = FakeProgress::default();
        let mut app = start(&progress);
        app.start_tour(TourId::Welcome, Destination::Videos, false)
            .unwrap();
        app.tour_next();
        app.start_tour(TourId::Welcome, Destination::Videos, false)
            .unwrap();
        assert_eq!(at(&app), 1);
    }

    #[test]
    fn a_failed_save_does_not_stop_the_tour() {
        let progress = FakeProgress::default();
        let mut app = start(&progress);
        *progress.fail.borrow_mut() = true;
        app.start_tour(TourId::Welcome, Destination::Videos, false)
            .unwrap();
        app.tour_next();
        assert_eq!(at(&app), 2);
        assert_eq!(progress.state(TourId::Welcome), None);
    }

    #[test]
    fn unreadable_progress_still_opens_bardo() {
        let progress = FakeProgress::default();
        start(&progress).decline_tour_offer(true);
        *progress.fail.borrow_mut() = true;
        let app = start(&progress);
        assert!(app.tour_offer(), "every tour as never seen");
        assert!(app.tour_is_new(TourId::Welcome));
    }

    #[test]
    fn reset_forgets_every_tour_and_offers_again() {
        let progress = FakeProgress::default();
        let mut app = start(&progress);
        app.start_tour(TourId::Welcome, Destination::Videos, false)
            .unwrap();
        app.tour_close();
        app.reset_tours().unwrap();
        assert!(app.tour_offer());
        assert_eq!(app.resumable_tour(), None);
        assert!(app.tour_is_new(TourId::Welcome));
        assert_eq!(progress.state(TourId::Welcome), None);
    }

    fn saved(progress: &FakeProgress, tour: TourId, version: u32, state: TourState) {
        progress.rows.borrow_mut().push(TourProgress {
            profile: ProfileId::new(),
            tour,
            version,
            state,
            last_step: 0,
            updated_at: SystemTime::UNIX_EPOCH,
        });
    }

    fn mark(app: &Bardo, screen: Destination) -> Option<bool> {
        app.screen_tour(screen, true).map(|tour| tour.new)
    }

    #[test]
    fn each_screen_and_stage_with_a_tour_finds_it() {
        let screens = [
            (Destination::Research, TourId::Research),
            (Destination::Themes, TourId::Themes),
            (Destination::Performance, TourId::Performance),
            (Destination::Videos, TourId::Projects),
            (Destination::Narrators, TourId::Personas),
            (Destination::Products, TourId::Products),
            (Destination::World, TourId::World),
            (Destination::Highlights, TourId::Highlights),
            (Destination::Styles, TourId::Styles),
            (Destination::Templates, TourId::Templates),
            (Destination::Channels, TourId::Channels),
            (Destination::Accounts, TourId::Accounts),
            (Destination::Costs, TourId::Costs),
            (Destination::Jobs, TourId::Jobs),
        ];
        for (screen, tour) in screens {
            assert_eq!(Tour::of_screen(screen).map(|t| t.id), Some(tour));
        }
        let stages = [
            (Stage::Dossier, TourId::Dossier),
            (Stage::Brief, TourId::Brief),
            (Stage::Highlight, TourId::Highlight),
            (Stage::Script, TourId::Script),
            (Stage::Narration, TourId::Narration),
            (Stage::Capture, TourId::Capture),
            (Stage::Scenes, TourId::Scenes),
            (Stage::Clips, TourId::Clips),
            (Stage::Edit, TourId::Editor),
            (Stage::Render, TourId::Render),
            (Stage::Publish, TourId::Publish),
        ];
        for (stage, tour) in stages {
            assert_eq!(Tour::of(TourPlace::Stage(stage)).map(|t| t.id), Some(tour));
        }
        let tabs = [
            (SettingsTab::Keys, TourId::Keys),
            (SettingsTab::Networks, TourId::Networks),
            (SettingsTab::Appearance, TourId::Appearance),
            (SettingsTab::Work, TourId::WorkSettings),
            (SettingsTab::Language, TourId::LanguageSettings),
            (SettingsTab::Metrics, TourId::MetricsSync),
            (SettingsTab::Publishing, TourId::BackgroundAgent),
            (SettingsTab::About, TourId::About),
            (SettingsTab::Backup, TourId::Backup),
            (SettingsTab::Storage, TourId::Storage),
            (SettingsTab::Project, TourId::ProjectKeys),
            (SettingsTab::Dossier, TourId::DossierSettings),
            (SettingsTab::Checks, TourId::ChecksSettings),
            (SettingsTab::MediaBanks, TourId::MediaBanks),
            (SettingsTab::MotionGuides, TourId::MotionGuideSettings),
            (SettingsTab::CustomScenes, TourId::CustomSceneSettings),
            (SettingsTab::ThreeD, TourId::ThreeDSettings),
        ];
        for (tab, tour) in tabs {
            assert_eq!(Tour::of(TourPlace::Settings(tab)).map(|t| t.id), Some(tour));
        }
        assert_eq!(
            Tour::of(TourPlace::Missed).map(|t| t.id),
            Some(TourId::Missed)
        );
        let editor: Vec<_> = Tour::at(TourPlace::Stage(Stage::Edit))
            .map(|tour| tour.id)
            .collect();
        assert_eq!(editor, [TourId::Editor, TourId::EditorMore], "in two parts");
        for tour in Tour::ALL {
            assert_eq!(Tour::get(tour.id), tour);
        }
        let mut ids: Vec<_> = Tour::ALL.iter().map(|tour| tour.id.code()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), TourId::ALL.len(), "every tour, once");
    }

    #[test]
    fn place_tours_have_three_to_seven_steps_on_their_place() {
        for tour in Tour::ALL {
            let Some(place) = tour.place else {
                continue;
            };
            // Videos has a step for its list before those of a video.
            let most = if tour.id == TourId::Projects { 8 } else { 7 };
            assert!((3..=most).contains(&tour.len()), "{:?}", tour.id);
            for step in tour.steps {
                let on_the_list = tour.id == TourId::Projects && step.key == "list";
                let opens = if on_the_list {
                    TourPlace::VideoList
                } else {
                    place
                };
                assert_eq!(
                    step.place,
                    Some(opens),
                    "{:?} {}: opens its place, so a resumed tour shows it",
                    tour.id,
                    step.key
                );
                assert!(
                    step.guide.is_some(),
                    "{:?} {}: learn more",
                    tour.id,
                    step.key
                );
            }
        }
    }

    #[test]
    fn a_stage_offers_its_tour_once_it_has_made_something() {
        let progress = FakeProgress::default();
        let mut app = start(&progress);
        assert_eq!(app.stage_tour(Stage::Script, false), None, "no script yet");
        assert_eq!(app.stage_tour(Stage::Edit, false), None, "no cut yet");
        assert_eq!(
            app.stage_tour(Stage::Scenes, true),
            Some(ScreenTour {
                tour: TourId::Scenes,
                new: true
            })
        );
        app.start_tour(TourId::Scenes, Destination::Videos, false)
            .unwrap();
        assert_eq!(app.tour_skip(), TourMove::Left(Destination::Videos));
        assert_eq!(
            app.stage_tour(Stage::Scenes, true).map(|tour| tour.new),
            Some(false),
            "dismissed"
        );
        assert_eq!(
            app.stage_tour(Stage::Clips, true).map(|tour| tour.new),
            Some(true),
            "each stage keeps its own"
        );
    }

    #[test]
    fn the_editor_offers_its_second_part_once_the_first_is_done() {
        let progress = FakeProgress::default();
        let mut app = start(&progress);
        let offered = |app: &Bardo| app.stage_tour(Stage::Edit, true);
        assert_eq!(app.stage_tour(Stage::Edit, false), None, "no cut yet");
        assert_eq!(
            offered(&app),
            Some(ScreenTour {
                tour: TourId::Editor,
                new: true
            })
        );
        // Closed midway: part one is still the one offered.
        app.start_tour(TourId::Editor, Destination::Videos, false)
            .unwrap();
        app.tour_close();
        assert_eq!(offered(&app).map(|tour| tour.tour), Some(TourId::Editor));
        app.start_tour(TourId::Editor, Destination::Videos, false)
            .unwrap();
        while app.tour_next() != TourMove::Finished {}
        assert_eq!(
            offered(&app),
            Some(ScreenTour {
                tour: TourId::EditorMore,
                new: true
            }),
            "part two, still new"
        );
        app.start_tour(TourId::EditorMore, Destination::Videos, false)
            .unwrap();
        app.tour_skip();
        assert_eq!(
            offered(&app),
            Some(ScreenTour {
                tour: TourId::Editor,
                new: false
            }),
            "both done: part one again, without the mark"
        );
    }

    #[test]
    fn the_editor_button_takes_a_closed_tour_back_to_its_step() {
        let progress = FakeProgress::default();
        let mut app = start(&progress);
        let from = Destination::Videos;
        let step = |app: &Bardo| app.tour_step(false).map(|step| step.number);
        app.continue_tour(TourId::Editor, from, false).unwrap();
        assert_eq!(step(&app), Some(1), "never run: from the start");
        app.tour_next();
        app.tour_next();
        app.tour_close();
        app.continue_tour(TourId::Editor, from, false).unwrap();
        assert_eq!(step(&app), Some(3), "closed on the third step");
        while app.tour_next() != TourMove::Finished {}
        app.continue_tour(TourId::Editor, from, false).unwrap();
        assert_eq!(step(&app), Some(1), "done: from the start again");
    }

    #[test]
    fn a_stage_tour_opens_its_stage_first() {
        let mut app = start(&FakeProgress::default());
        assert_eq!(
            app.start_tour(TourId::Narration, Destination::Narrators, false),
            Ok(TourMove::Show(Some(TourPlace::Stage(Stage::Narration))))
        );
        assert_eq!(
            app.tour_next(),
            TourMove::Show(Some(TourPlace::Stage(Stage::Narration)))
        );
    }

    #[test]
    fn a_missing_scene_passes_over_its_step() {
        // No scene picked, so no inspector: the scene step goes. A picked
        // scene with nothing to draw again lights the inspector instead,
        // and with no inspector either the card centres.
        let mut run = TourRun::new(&SCENES, 3, Destination::Videos);
        assert_eq!(
            run.spot(|anchor| anchor != TourAnchor::Inspector),
            Spot::Skip
        );
        run.next();
        assert_eq!(
            run.spot(|anchor| anchor == TourAnchor::Inspector),
            Spot::Lit(TourAnchor::Inspector)
        );
        assert_eq!(run.spot(|_| false), Spot::Center);
    }

    #[test]
    fn a_screen_with_nothing_to_show_offers_no_tour() {
        let app = start(&FakeProgress::default());
        assert_eq!(app.screen_tour(Destination::Research, false), None);
        assert_eq!(app.screen_tour(Destination::Jobs, false), None, "no jobs");
        assert_eq!(app.screen_tour(Destination::Guide, true), None, "no tour");
    }

    #[test]
    fn the_first_visit_with_content_marks_the_tour_new() {
        let app = start(&FakeProgress::default());
        assert_eq!(
            app.screen_tour(Destination::Themes, true),
            Some(ScreenTour {
                tour: TourId::Themes,
                new: true
            })
        );
        assert_eq!(app.tour_step(false), None, "it never starts on its own");
    }

    #[test]
    fn completing_or_dismissing_the_tour_takes_the_mark_away() {
        let progress = FakeProgress::default();
        let mut app = start(&progress);
        app.start_tour(TourId::Research, Destination::Research, false)
            .unwrap();
        assert_eq!(mark(&app, Destination::Research), Some(true), "under way");
        app.tour_close();
        assert_eq!(
            mark(&app, Destination::Research),
            Some(true),
            "closed midway"
        );
        app.resume_tour(Destination::Research, false).unwrap();
        while app.tour_next() != TourMove::Finished {}
        assert_eq!(mark(&app, Destination::Research), Some(false), "completed");

        app.start_tour(TourId::Themes, Destination::Themes, false)
            .unwrap();
        assert_eq!(app.tour_skip(), TourMove::Left(Destination::Themes));
        assert_eq!(mark(&app, Destination::Themes), Some(false), "dismissed");

        let app = start(&progress);
        assert_eq!(mark(&app, Destination::Research), Some(false), "kept");
        assert_eq!(mark(&app, Destination::Performance), Some(true));
    }

    #[test]
    fn new_content_brings_the_mark_back() {
        let progress = FakeProgress::default();
        // Completed at a version below the tour's (the tours are at 1, and
        // the fake keeps a 0 the database would refuse).
        saved(
            &progress,
            TourId::Performance,
            PERFORMANCE.version - 1,
            TourState::Completed,
        );
        let app = start(&progress);
        assert_eq!(mark(&app, Destination::Performance), Some(true));
    }

    #[test]
    fn turning_the_setting_off_hides_the_mark_and_keeps_the_tour() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let secrets = Arc::new(bardo_storage::MemorySecretStore::default());
        let mut app = Bardo::start(
            Repositories::shared(Arc::clone(&db), secrets.clone()),
            testing::providers(),
            None,
        )
        .unwrap();
        assert!(app.offers_screen_tours(), "on by default");
        app.set_offer_screen_tours(false).unwrap();
        assert_eq!(mark(&app, Destination::Research), Some(false));

        let mut app = Bardo::start(
            Repositories::shared(db, secrets),
            testing::providers(),
            None,
        )
        .unwrap();
        assert!(!app.offers_screen_tours(), "remembered");
        app.set_offer_screen_tours(true).unwrap();
        assert_eq!(mark(&app, Destination::Research), Some(true));
    }

    #[test]
    fn reset_tours_marks_screen_tours_new_again() {
        let progress = FakeProgress::default();
        saved(
            &progress,
            TourId::Themes,
            THEMES.version,
            TourState::Dismissed,
        );
        let mut app = start(&progress);
        assert_eq!(mark(&app, Destination::Themes), Some(false));
        app.reset_tours().unwrap();
        assert_eq!(mark(&app, Destination::Themes), Some(true));
    }

    #[test]
    fn the_missed_posts_list_runs_its_own_tour_and_holds_the_others() {
        let mut app = start(&FakeProgress::default());
        assert_eq!(
            app.start_tour(TourId::Publish, Destination::Videos, true),
            Err(TourError::MissedPostsOpen),
            "the others wait behind the list"
        );
        assert_eq!(
            app.start_tour(TourId::Missed, Destination::Videos, true),
            Ok(TourMove::Show(Some(TourPlace::Missed)))
        );
        assert_eq!(
            app.tour_step(true).map(|step| step.tour),
            Some(TourId::Missed)
        );
        app.tour_next();
        assert_eq!(at(&app), 2);
        assert_eq!(
            app.tour_step(false).map(|step| step.number),
            Some(2),
            "and without it"
        );
    }

    #[test]
    fn the_missed_posts_tour_offers_itself_while_the_list_is_up() {
        let mut app = start(&FakeProgress::default());
        assert_eq!(app.place_tour(TourPlace::Missed, false), None, "no list");
        assert_eq!(
            app.place_tour(TourPlace::Missed, true),
            Some(ScreenTour {
                tour: TourId::Missed,
                new: true
            })
        );
        app.start_tour(TourId::Missed, Destination::Videos, true)
            .unwrap();
        while app.tour_next() != TourMove::Finished {}
        assert_eq!(
            app.place_tour(TourPlace::Missed, true).map(|tour| tour.new),
            Some(false)
        );
    }

    #[test]
    fn a_missed_post_step_without_its_buttons_lights_the_list() {
        // The first post is being given a new time: its buttons are gone.
        let run = TourRun::new(&MISSED, 1, Destination::Videos);
        assert_eq!(
            run.spot(|anchor| anchor == control(Control::MissedList)),
            Spot::Lit(control(Control::MissedList))
        );
        assert_eq!(run.spot(|_| false), Spot::Center, "the list is closed");
    }

    #[test]
    fn the_networks_tab_offers_its_tour_and_opens_the_tab() {
        let mut app = start(&FakeProgress::default());
        let networks = TourPlace::Settings(SettingsTab::Networks);
        assert_eq!(
            app.place_tour(networks, true).map(|tour| tour.tour),
            Some(TourId::Networks)
        );
        assert_eq!(
            app.start_tour(TourId::Networks, Destination::Videos, false),
            Ok(TourMove::Show(Some(networks)))
        );
    }

    #[test]
    fn the_publish_tour_falls_back_where_a_network_does_not_upload() {
        let mut run = TourRun::new(&PUBLISH, 1, Destination::Videos);
        let inspector = TourAnchor::Inspector;
        let only_the_inspector = |anchor| anchor == inspector;
        // No network to show a post of.
        assert_eq!(run.spot(only_the_inspector), Spot::Lit(inspector));
        run.next();
        assert_eq!(run.spot(only_the_inspector), Spot::Lit(inspector));
        // Another network or a Short: no thumbnail card, so the inspector.
        run.next();
        run.next();
        assert_eq!(run.spot(only_the_inspector), Spot::Lit(inspector));
        let upload = control(Control::PublishUpload);
        // Nothing to credit: the upload, whose review says where the
        // credits go and asks for the synthetic-content label.
        run.next();
        assert_eq!(run.spot(|anchor| anchor == upload), Spot::Lit(upload));
    }

    #[test]
    fn every_settings_tab_offers_its_own_tour() {
        let app = start(&FakeProgress::default());
        for tab in SettingsTab::ALL {
            let offered = app
                .place_tour(TourPlace::Settings(tab), true)
                .unwrap_or_else(|| panic!("{tab:?} offers no tour"));
            assert_eq!(
                Tour::get(offered.tour).place,
                Some(TourPlace::Settings(tab))
            );
            assert!(offered.new);
        }
    }

    #[test]
    fn the_costs_tour_lights_the_figure_of_a_tab_not_shown() {
        // Bancada shows the budgets or the rates, one at a time.
        let mut run = TourRun::new(&COSTS, 2, Destination::Videos);
        let shown = |anchor| anchor == TourAnchor::Summary;
        assert_eq!(run.spot(shown), Spot::Lit(TourAnchor::Summary));
        run.next();
        assert_eq!(run.spot(shown), Spot::Lit(TourAnchor::Summary));
        // A month without spend: no channels, no videos.
        run.next();
        assert_eq!(run.spot(shown), Spot::Center);
        run.next();
        assert_eq!(run.spot(shown), Spot::Skip);
        // Nor any project's spend.
        assert!(run.step_over().is_some());
        assert_eq!(run.spot(shown), Spot::Skip);
        assert_eq!(run.step_over(), None, "the last step: done");
    }

    #[test]
    fn the_jobs_tour_lights_the_panel_without_jobs_to_show() {
        let mut app = start(&FakeProgress::default());
        assert_eq!(
            app.start_tour(TourId::Jobs, Destination::Themes, false),
            Ok(TourMove::Show(Some(TourPlace::Screen(Destination::Jobs))))
        );
        let panel = control(Control::JobsPanel);
        let only_the_panel = |anchor| anchor == panel;
        for _ in 0..JOBS.len() {
            assert_eq!(app.tour_spot(only_the_panel), Some(Spot::Lit(panel)));
            app.tour_next();
        }
        assert_eq!(app.tour_step(false), None, "finished");
    }

    #[test]
    fn the_keys_tour_lights_the_first_card_before_any_key_is_saved() {
        let mut run = TourRun::new(&KEYS, 2, Destination::Videos);
        let card = control(Control::KeyCard);
        assert_eq!(run.spot(|anchor| anchor == card), Spot::Lit(card));
        run.next();
        run.next();
        // No key saved: no Test key to light.
        assert_eq!(run.spot(|anchor| anchor == card), Spot::Lit(card));
    }

    #[test]
    fn moves_without_a_tour_do_nothing() {
        let mut app = start(&FakeProgress::default());
        assert_eq!(app.tour_next(), TourMove::Closed);
        assert_eq!(app.tour_back(), TourMove::Closed);
        assert_eq!(app.tour_skip(), TourMove::Closed);
        assert_eq!(app.tour_step_over(), TourMove::Closed);
        assert_eq!(app.tour_spot(|_| true), None);
    }

    #[test]
    fn works_against_real_sqlite() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let secrets = Arc::new(bardo_storage::MemorySecretStore::default());
        let mut app = Bardo::start(
            Repositories::shared(Arc::clone(&db), secrets.clone()),
            testing::providers(),
            None,
        )
        .unwrap();
        app.start_tour(TourId::Welcome, Destination::Videos, false)
            .unwrap();
        app.tour_next();
        app.tour_close();
        let mut app = Bardo::start(
            Repositories::shared(db, secrets),
            testing::providers(),
            None,
        )
        .unwrap();
        assert!(!app.tour_offer());
        app.resume_tour(Destination::Videos, false).unwrap();
        assert_eq!(at(&app), 2);
    }
}
