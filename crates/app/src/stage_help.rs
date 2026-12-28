//! What the help button's menu says of a video's stages outside the
//! dossier (issue #558): Brief, Script, Narration, Capture, Scenes'
//! end card, Render and Publish. Each sentence is the text an info mark
//! beside a title or a free button held, offered only while what it
//! explains is on screen; the interface adds the guide section that
//! says more. The marks that stay (a click that spends money, one that
//! cannot be undone, a network's rule) have no sentence here.

use crate::{Bardo, Text};

/// What the Capture stage draws that a sentence explains. Each part
/// beside a take had its mark on the first take only, so each is about
/// the first take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CaptureShown {
    /// What the performed takes cost so far, over the takes.
    pub spend: bool,
    /// The first take has its mode and its analysis.
    pub analysis: bool,
    /// The first take has its control video.
    pub control: bool,
    /// The first take's control video is in Depth mode: its set shows.
    pub set: bool,
    /// The first take's control video is built: it plays and is approved.
    pub review: bool,
    /// The first take has its performed clip.
    pub performed: bool,
    /// The first take's performed clip shows its preflight checks.
    pub preflight: bool,
}

/// What the Publish stage draws that a sentence explains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PublishShown {
    /// The picked network's post has its chapters card.
    pub chapters: bool,
    /// The picked network's post has its thumbnail card.
    pub thumbnail: bool,
    /// The picked network's render credits what is not the user's own.
    pub credits: bool,
    /// The picked network takes a post: its link, or the linked post.
    pub post: bool,
    /// The linked post is synced: where its sync stands shows.
    pub sync: bool,
    /// An ad: what the user acknowledges before it goes out.
    pub ad_review: bool,
    /// An ad: its export for ad managers.
    pub placements: bool,
}

/// The stage on screen and what it draws, as far as its help cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StagePage {
    /// `loaded`: the brief was read and its cards show; `confirm`: it is not confirmed
    /// yet, so *Confirm the brief* is offered.
    Brief { loaded: bool, confirm: bool },
    /// A highlight: what it was cut from and whom it credits.
    Highlight,
    /// `version_of`: the video is a version of another; `versions`: the
    /// channels it could be made again for are listed.
    Script { version_of: bool, versions: bool },
    /// `delivery`: the style's delivery notes show; `player`: a
    /// narration plays with its words.
    Narration { delivery: bool, player: bool },
    /// `None`: no recording yet, the stage is empty.
    Capture(Option<CaptureShown>),
    /// `end_card`: the scene in the inspector is the ad's end card.
    Scenes { end_card: bool },
    /// `None`: the review could not be read. `settings`: a network is
    /// in the inspector, with this video's settings for it.
    Render(Option<RenderShown>),
    /// `None`: the stage could not be read.
    Publish(Option<PublishShown>),
}

/// What the Render stage draws that a sentence explains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RenderShown {
    /// A network is in the inspector, with this video's settings for it.
    pub settings: bool,
}

/// A sentence of a stage's help menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageHelp {
    /// What a brief is.
    Brief,
    /// The video's own copy of the claims.
    BriefClaims,
    /// The offer, the call to action and the link are this video's.
    BriefWords,
    /// What confirming the brief opens.
    BriefConfirm,
    /// Whom a highlight credits, and where.
    HighlightCredit,
    /// A version adapts its original's sentences.
    VersionOf,
    /// What making the video again for another channel keeps.
    Versions,
    /// The delivery notes of the video's style.
    Delivery,
    /// The spoken word is highlighted; a click plays from a word.
    NarrationWords,
    /// What the performed takes cost so far and are still to cost.
    TakeSpend,
    /// What a take is and how its cuts move.
    Takes,
    /// What the take model receives in each mode.
    TakeMode,
    /// The analysis runs on this computer, free.
    TakeAnalysis,
    /// What a control video is.
    ControlVideo,
    /// The set behind a Depth take.
    TakeSet,
    /// Watching and approving a control video.
    ControlReview,
    /// What a performed clip is made from.
    Performed,
    /// The free checks before anything is paid.
    Preflight,
    /// The ad's last scene, composed by Bardo.
    EndCard,
    /// What a render makes, per network.
    Render,
    /// This video's own settings for a network's file.
    RenderSettings,
    /// What Publish prepares, exports and uploads.
    Publish,
    /// The chapters of a long YouTube video.
    Chapters,
    /// The thumbnail of a long YouTube video.
    Thumbnail,
    /// Where the credits go in each post.
    Credits,
    /// Asking the media banks about each credited file again.
    CreditsRecheck,
    /// Pasting the post's link, and what it brings.
    Post,
    /// What a sync reads and uses of each network's allowance.
    Sync,
    /// What an ad's review lists.
    AdReview,
    /// The export for ad managers.
    Placements,
    /// The texts written for every shape.
    PlacementTexts,
    /// The window each picture fills a shape through.
    PlacementWindows,
}

impl StageHelp {
    /// The sentence: the text the info mark held.
    pub fn text(self) -> Text {
        match self {
            StageHelp::Brief => Text::BriefInfo,
            StageHelp::BriefClaims => Text::BriefClaimsInfo,
            StageHelp::BriefWords => Text::BriefWordsInfo,
            StageHelp::BriefConfirm => Text::BriefConfirmHint,
            StageHelp::HighlightCredit => Text::HighlightVideoCreditInfo,
            StageHelp::VersionOf => Text::VersionAdaptHint,
            StageHelp::Versions => Text::VersionsHint,
            StageHelp::Delivery => Text::StyleUseDeliveryHint,
            StageHelp::NarrationWords => Text::NarrationWordsHint,
            StageHelp::TakeSpend => Text::TakeSpendHint,
            StageHelp::Takes => Text::CaptureTakesHint,
            StageHelp::TakeMode => Text::CaptureModeHint,
            StageHelp::TakeAnalysis => Text::AnalysisHint,
            StageHelp::ControlVideo => Text::ControlHint,
            StageHelp::TakeSet => Text::SetHint,
            StageHelp::ControlReview => Text::ControlReviewHint,
            StageHelp::Performed => Text::PerformedHint,
            StageHelp::Preflight => Text::PreflightHint,
            StageHelp::EndCard => Text::EndCardHint,
            StageHelp::Render => Text::RenderInfo,
            StageHelp::RenderSettings => Text::RenderSettingsHint,
            StageHelp::Publish => Text::ExportInfo,
            StageHelp::Chapters => Text::ChaptersHint,
            StageHelp::Thumbnail => Text::ThumbnailHint,
            StageHelp::Credits => Text::CreditsHint,
            StageHelp::CreditsRecheck => Text::RecheckHint,
            StageHelp::Post => Text::PublicationMarkHint,
            StageHelp::Sync => Text::MetricsSyncHint,
            StageHelp::AdReview => Text::AdReviewHint,
            StageHelp::Placements => Text::PlacementHint,
            StageHelp::PlacementTexts => Text::PlacementTextsHint,
            StageHelp::PlacementWindows => Text::PlacementWindowsHint,
        }
    }

    /// What the sentence is about, said before it, where the text does
    /// not name it: the title or the button the mark stood beside.
    pub fn name(self) -> Option<Text> {
        Some(match self {
            StageHelp::HighlightCredit => Text::HighlightVideoCredit,
            StageHelp::BriefWords => Text::BriefWordsTitle,
            StageHelp::BriefConfirm => Text::BriefConfirm,
            StageHelp::Versions => Text::VersionsTitle,
            StageHelp::Delivery => Text::StyleUseDeliveryTitle,
            StageHelp::TakeSpend => Text::TakeSpendTitle,
            StageHelp::TakeMode => Text::CaptureModeLabel,
            StageHelp::ControlVideo => Text::ControlTitle,
            StageHelp::TakeSet => Text::SetLabel,
            StageHelp::ControlReview => Text::ControlApprove,
            StageHelp::Performed => Text::PerformedTitle,
            StageHelp::Preflight => Text::PreflightTitle,
            StageHelp::EndCard => Text::EndCardTitle,
            StageHelp::RenderSettings => Text::RenderSettingsTitle,
            StageHelp::Chapters => Text::ChaptersTitle,
            StageHelp::Thumbnail => Text::ThumbnailTitle,
            StageHelp::Credits => Text::CreditsTitle,
            StageHelp::CreditsRecheck => Text::RecheckPages,
            StageHelp::Post => Text::PublicationTitle,
            StageHelp::AdReview => Text::AdReviewTitle,
            StageHelp::Placements => Text::PlacementTitle,
            StageHelp::PlacementTexts => Text::PlacementTextsTitle,
            StageHelp::PlacementWindows => Text::PlacementWindowsTitle,
            StageHelp::Brief
            | StageHelp::BriefClaims
            | StageHelp::VersionOf
            | StageHelp::NarrationWords
            | StageHelp::Takes
            | StageHelp::TakeAnalysis
            | StageHelp::Render
            | StageHelp::Publish
            | StageHelp::Sync => return None,
        })
    }

    /// The help menu's sentences for what is on screen, in the order
    /// the stage shows what they explain.
    pub fn of(page: StagePage) -> Vec<StageHelp> {
        let mut help = Vec::new();
        let mut when = |on: bool, sentence: StageHelp| {
            if on {
                help.push(sentence);
            }
        };
        match page {
            StagePage::Brief { loaded, confirm } => {
                when(loaded, StageHelp::Brief);
                when(loaded, StageHelp::BriefClaims);
                when(loaded, StageHelp::BriefWords);
                when(loaded && confirm, StageHelp::BriefConfirm);
            }
            StagePage::Highlight => when(true, StageHelp::HighlightCredit),
            StagePage::Script {
                version_of,
                versions,
            } => {
                when(version_of, StageHelp::VersionOf);
                when(versions, StageHelp::Versions);
            }
            StagePage::Narration { delivery, player } => {
                when(delivery, StageHelp::Delivery);
                when(player, StageHelp::NarrationWords);
            }
            StagePage::Capture(None) => {}
            StagePage::Capture(Some(shown)) => {
                when(shown.spend, StageHelp::TakeSpend);
                when(true, StageHelp::Takes);
                when(shown.analysis, StageHelp::TakeMode);
                when(shown.analysis, StageHelp::TakeAnalysis);
                when(shown.control, StageHelp::ControlVideo);
                when(shown.control && shown.set, StageHelp::TakeSet);
                when(shown.control && shown.review, StageHelp::ControlReview);
                when(shown.performed, StageHelp::Performed);
                when(shown.performed && shown.preflight, StageHelp::Preflight);
            }
            StagePage::Scenes { end_card } => when(end_card, StageHelp::EndCard),
            StagePage::Render(None) => {}
            StagePage::Render(Some(shown)) => {
                when(true, StageHelp::Render);
                when(shown.settings, StageHelp::RenderSettings);
            }
            StagePage::Publish(None) => {}
            StagePage::Publish(Some(shown)) => {
                when(true, StageHelp::Publish);
                when(shown.chapters, StageHelp::Chapters);
                when(shown.thumbnail, StageHelp::Thumbnail);
                when(shown.credits, StageHelp::Credits);
                when(shown.credits, StageHelp::CreditsRecheck);
                when(shown.post, StageHelp::Post);
                when(shown.post && shown.sync, StageHelp::Sync);
                when(shown.ad_review, StageHelp::AdReview);
                when(shown.placements, StageHelp::Placements);
                when(shown.placements, StageHelp::PlacementTexts);
                when(shown.placements, StageHelp::PlacementWindows);
            }
        }
        help
    }
}

impl Bardo {
    /// A sentence of a stage's help as the menu says it, with the title
    /// it explains named first where the text does not name it.
    pub fn stage_help(&self, help: StageHelp) -> String {
        let text = self.text(help.text());
        match help.name() {
            Some(name) => self.text_with(
                Text::HelpNamed,
                &[("name", &self.text(name)), ("text", &text)],
            ),
            None => text.into_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bardo_storage::{Database, MemorySecretStore};

    use super::*;
    use crate::{Repositories, testing};

    fn app() -> Bardo {
        Bardo::start(
            Repositories::shared(
                Arc::new(Database::open_in_memory().unwrap()),
                Arc::new(MemorySecretStore::default()),
            ),
            testing::providers(),
            Some("en-US"),
        )
        .unwrap()
    }

    #[test]
    fn the_brief_explains_its_cards_while_they_show() {
        // A brief that could not be read shows its error alone.
        assert!(
            StageHelp::of(StagePage::Brief {
                loaded: false,
                confirm: true
            })
            .is_empty()
        );
        assert_eq!(
            StageHelp::of(StagePage::Brief {
                loaded: true,
                confirm: true
            }),
            [
                StageHelp::Brief,
                StageHelp::BriefClaims,
                StageHelp::BriefWords,
                StageHelp::BriefConfirm
            ]
        );
        // A confirmed brief offers the way to the script instead.
        assert!(
            !StageHelp::of(StagePage::Brief {
                loaded: true,
                confirm: false
            })
            .contains(&StageHelp::BriefConfirm)
        );
    }

    #[test]
    fn the_script_explains_versions_only_where_they_show() {
        let of = |version_of, versions| {
            StageHelp::of(StagePage::Script {
                version_of,
                versions,
            })
        };
        assert!(of(false, false).is_empty());
        assert_eq!(of(true, false), [StageHelp::VersionOf]);
        assert_eq!(of(false, true), [StageHelp::Versions]);
        assert_eq!(of(true, true), [StageHelp::VersionOf, StageHelp::Versions]);
    }

    #[test]
    fn the_narration_explains_what_it_has() {
        let of = |delivery, player| StageHelp::of(StagePage::Narration { delivery, player });
        assert!(of(false, false).is_empty());
        assert_eq!(of(true, false), [StageHelp::Delivery]);
        assert_eq!(
            of(true, true),
            [StageHelp::Delivery, StageHelp::NarrationWords]
        );
    }

    #[test]
    fn capture_explains_each_part_of_the_first_take_while_it_shows() {
        assert!(StageHelp::of(StagePage::Capture(None)).is_empty());
        assert_eq!(
            StageHelp::of(StagePage::Capture(Some(CaptureShown::default()))),
            [StageHelp::Takes]
        );
        let everything = CaptureShown {
            spend: true,
            analysis: true,
            control: true,
            set: true,
            review: true,
            performed: true,
            preflight: true,
        };
        assert_eq!(
            StageHelp::of(StagePage::Capture(Some(everything))),
            [
                StageHelp::TakeSpend,
                StageHelp::Takes,
                StageHelp::TakeMode,
                StageHelp::TakeAnalysis,
                StageHelp::ControlVideo,
                StageHelp::TakeSet,
                StageHelp::ControlReview,
                StageHelp::Performed,
                StageHelp::Preflight
            ]
        );
        // The set, the review and the preflight belong to parts that
        // must show themselves.
        let orphans = CaptureShown {
            set: true,
            review: true,
            preflight: true,
            ..CaptureShown::default()
        };
        assert_eq!(
            StageHelp::of(StagePage::Capture(Some(orphans))),
            [StageHelp::Takes]
        );
    }

    #[test]
    fn scenes_explain_the_end_card_while_it_is_in_the_inspector() {
        assert!(StageHelp::of(StagePage::Scenes { end_card: false }).is_empty());
        assert_eq!(
            StageHelp::of(StagePage::Scenes { end_card: true }),
            [StageHelp::EndCard]
        );
    }

    #[test]
    fn render_explains_itself_then_the_settings_in_the_inspector() {
        assert!(StageHelp::of(StagePage::Render(None)).is_empty());
        assert_eq!(
            StageHelp::of(StagePage::Render(Some(RenderShown { settings: false }))),
            [StageHelp::Render]
        );
        assert_eq!(
            StageHelp::of(StagePage::Render(Some(RenderShown { settings: true }))),
            [StageHelp::Render, StageHelp::RenderSettings]
        );
    }

    #[test]
    fn publish_explains_only_the_panels_on_screen() {
        assert!(StageHelp::of(StagePage::Publish(None)).is_empty());
        assert_eq!(
            StageHelp::of(StagePage::Publish(Some(PublishShown::default()))),
            [StageHelp::Publish]
        );
        let everything = PublishShown {
            chapters: true,
            thumbnail: true,
            credits: true,
            post: true,
            sync: true,
            ad_review: true,
            placements: true,
        };
        assert_eq!(
            StageHelp::of(StagePage::Publish(Some(everything))),
            [
                StageHelp::Publish,
                StageHelp::Chapters,
                StageHelp::Thumbnail,
                StageHelp::Credits,
                StageHelp::CreditsRecheck,
                StageHelp::Post,
                StageHelp::Sync,
                StageHelp::AdReview,
                StageHelp::Placements,
                StageHelp::PlacementTexts,
                StageHelp::PlacementWindows
            ]
        );
        // A sync is explained only beside a post.
        let no_post = PublishShown {
            sync: true,
            ..PublishShown::default()
        };
        assert_eq!(
            StageHelp::of(StagePage::Publish(Some(no_post))),
            [StageHelp::Publish]
        );
    }

    #[test]
    fn a_sentence_names_the_title_it_explains() {
        let app = app();
        assert_eq!(
            app.stage_help(StageHelp::NarrationWords),
            "The word being spoken is highlighted. Click a word to play from there, or click \
             or drag on the wave to go to that moment. The marks over the wave are the check's \
             notes: pick one to hear it and see its note."
        );
        assert!(
            app.stage_help(StageHelp::TakeMode)
                .starts_with("Mode: What the take model receives")
        );
        assert!(
            app.stage_help(StageHelp::CreditsRecheck)
                .starts_with("Check the pages again: Free:")
        );
    }

    #[test]
    fn every_sentence_has_words_in_both_languages() {
        let all = [
            StageHelp::Brief,
            StageHelp::BriefClaims,
            StageHelp::BriefWords,
            StageHelp::BriefConfirm,
            StageHelp::VersionOf,
            StageHelp::Versions,
            StageHelp::Delivery,
            StageHelp::NarrationWords,
            StageHelp::TakeSpend,
            StageHelp::Takes,
            StageHelp::TakeMode,
            StageHelp::TakeAnalysis,
            StageHelp::ControlVideo,
            StageHelp::TakeSet,
            StageHelp::ControlReview,
            StageHelp::Performed,
            StageHelp::Preflight,
            StageHelp::EndCard,
            StageHelp::Render,
            StageHelp::RenderSettings,
            StageHelp::Publish,
            StageHelp::Chapters,
            StageHelp::Thumbnail,
            StageHelp::Credits,
            StageHelp::CreditsRecheck,
            StageHelp::Post,
            StageHelp::Sync,
            StageHelp::AdReview,
            StageHelp::Placements,
            StageHelp::PlacementTexts,
            StageHelp::PlacementWindows,
        ];
        let app = app();
        for help in all {
            let said = app.stage_help(help);
            assert!(!said.trim().is_empty(), "{help:?}");
            // A named sentence does not repeat a placeholder.
            assert!(!said.contains('{'), "{help:?}: {said}");
        }
    }
}
