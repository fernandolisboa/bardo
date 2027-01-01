//! The stages of making a video, in order, and what the user does next in
//! them. Every interface style shows the same ones; where each stands is
//! worked out from the video's views (`bardo_app::project_stages`).

use serde::{Deserialize, Serialize};

/// A step of making a video, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stage {
    /// What is known about the video's topic (#435): the first stage of
    /// every video but an ad, optional.
    Dossier,
    /// The stretch of a source video this one is, and whom it credits
    /// (#709): the first stage of a highlight, and of no other.
    Highlight,
    /// What an ad says about its product: the first stage of an ad
    /// project, and of no other.
    Brief,
    Script,
    Narration,
    /// The takes of a capture (#189): shown only while the narration is a
    /// capture's.
    Capture,
    Scenes,
    Clips,
    Edit,
    Render,
    Publish,
}

impl Stage {
    pub const ALL: [Stage; 11] = [
        Stage::Dossier,
        Stage::Highlight,
        Stage::Brief,
        Stage::Script,
        Stage::Narration,
        Stage::Capture,
        Stage::Scenes,
        Stage::Clips,
        Stage::Edit,
        Stage::Render,
        Stage::Publish,
    ];

    /// Whether the stage is worked on in the projects screen; Edit opens
    /// the editor instead.
    pub fn is_page(self) -> bool {
        matches!(
            self,
            Stage::Dossier
                | Stage::Highlight
                | Stage::Brief
                | Stage::Script
                | Stage::Narration
                | Stage::Capture
                | Stage::Scenes
                | Stage::Clips
                | Stage::Render
                | Stage::Publish
        )
    }

    /// The stage's name in links (`bardo:go/videos/script`).
    pub fn code(self) -> &'static str {
        match self {
            Stage::Dossier => "dossier",
            Stage::Highlight => "highlight",
            Stage::Brief => "brief",
            Stage::Script => "script",
            Stage::Narration => "narration",
            Stage::Capture => "capture",
            Stage::Scenes => "scenes",
            Stage::Clips => "clips",
            Stage::Edit => "edit",
            Stage::Render => "render",
            Stage::Publish => "publish",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|stage| stage.code() == code)
    }
}

/// What the user does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    /// Review the dossier's waiting entries (#435).
    ReviewDossier(usize),
    /// Cut the highlight, whose making failed or was stopped (#709).
    CutHighlight,
    ConfirmBrief,
    /// Keep or drop the claims that changed in the product.
    DecideClaims(usize),
    CompleteBrief,
    WriteScript,
    ReviewScript,
    /// The brief changed after the script was written.
    RewriteScript,
    RecordNarration,
    RecordAgain,
    FixTakes(usize),
    PlanScenes,
    PlaceScenes,
    PlanAgain,
    /// Write the custom scenes that wait for a page, those that stopped
    /// included (#741).
    WriteCustomScenes(usize),
    /// The words the pages of custom scenes wait for changed.
    CheckWords(usize),
    /// Film the custom scenes whose clip is missing or old: free.
    FilmScenes(usize),
    /// Give the relief maps their ground and the 3D models their file
    /// (#735).
    SetUpThreeD(usize),
    /// Have Blender draw the 3D scenes whose clip is missing or old: free,
    /// and minutes long.
    DrawThreeD(usize),
    ReviewImages(usize),
    DrawImages(usize),
    ReviewClips(usize),
    AnimateClips(usize),
    /// Open the editor: the render waits for a cut.
    BuildCut,
    Render,
    RenderAgain,
    ResumeRender,
    Export,
    ExportAgain,
    ExportRest,
    ResumeExport,
    /// Exported and nothing posted yet: upload it, or link the post.
    Post,
}
