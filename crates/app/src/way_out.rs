//! What a refusal lacks, and the place of the app that gives it (issue
//! #965). A text that says why something cannot go on says what is missing
//! and stops; the button beside it, made from [`Bardo::ways_out`], carries
//! the place. A refusal is over once what it lacks is there, so a screen
//! that still holds one stops showing it ([`Bardo::is_over`]).

use bardo_domain::{
    BankFailure, HaltReason, MakingHalt, Provider, RunHalt, RunState, SignInFailureKind,
    VideoAnalysisProvider, VoiceFlag,
};

use crate::{
    AdAnglesMissing, Bardo, Destination, GuidePlace, KeyState, PerformedBlock, PostBlock, RunView,
    SettingsTab, Text, UploadBlock,
};

/// Where the button beside a refusal goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WayOut {
    /// Settings › Keys and plans, at this provider's row.
    Key(Provider),
    /// Settings › Keys and plans: one of several keys would do.
    Keys,
    /// Settings › Who does the work.
    Work,
    /// Settings › About, which holds the privacy policy.
    About,
    Accounts,
    Narrators,
    Channels,
    /// Settings › Networks, which holds the apps accounts connect with.
    Networks,
    /// Settings › Media banks.
    Banks,
    /// Settings › Dossier, which says whether ShareAlike is offered.
    Dossier,
    /// Settings › 3D scenes, which tests Blender.
    ThreeD,
}

impl WayOut {
    /// The button's name.
    pub fn label(self) -> Text {
        match self {
            WayOut::Key(_) | WayOut::Keys => Text::OpenKeysAndPlans,
            WayOut::Work => Text::OpenWhoDoesTheWork,
            WayOut::About => Text::OpenAbout,
            WayOut::Accounts => Text::OpenAccounts,
            WayOut::Narrators => Text::OpenNarrators,
            WayOut::Channels => Text::OpenChannels,
            WayOut::Networks => Text::OpenNetworkSettings,
            WayOut::Banks => Text::PoolOpenBanks,
            WayOut::Dossier => Text::OpenDossierSettings,
            WayOut::ThreeD => Text::ThreeDOpenSettings,
        }
    }

    pub fn place(self) -> GuidePlace {
        GuidePlace::Settings(match self {
            WayOut::Key(_) | WayOut::Keys => SettingsTab::Keys,
            WayOut::Work => SettingsTab::Work,
            WayOut::About => SettingsTab::About,
            WayOut::Networks => SettingsTab::Networks,
            WayOut::Banks => SettingsTab::MediaBanks,
            WayOut::Dossier => SettingsTab::Dossier,
            WayOut::ThreeD => SettingsTab::ThreeD,
            WayOut::Accounts => return GuidePlace::Screen(Destination::Accounts),
            WayOut::Narrators => return GuidePlace::Screen(Destination::Narrators),
            WayOut::Channels => return GuidePlace::Screen(Destination::Channels),
        })
    }

    /// Tells two buttons of one refusal apart.
    pub fn code(self) -> &'static str {
        match self {
            WayOut::Key(_) | WayOut::Keys => "keys",
            WayOut::Work => "work",
            WayOut::About => "about",
            WayOut::Accounts => "accounts",
            WayOut::Narrators => "narrators",
            WayOut::Channels => "channels",
            WayOut::Networks => "networks",
            WayOut::Banks => "banks",
            WayOut::Dossier => "dossier",
            WayOut::ThreeD => "three-d",
        }
    }
}

/// What a refusal lacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lack {
    /// The key, or the plan, of who writes the text.
    Writer,
    Key(Provider),
    /// This key, or another provider for the same work.
    KeyOrChoice(Provider),
    /// Any one of these.
    OneOf(&'static [Provider]),
    /// The keys of who researches and of who writes.
    Research,
    /// Another choice in Who does the work.
    Choice,
    Privacy,
    /// An account that is connected.
    Account,
    /// A narrator with the voice or the look the work asks for.
    Narrator,
    /// A channel, or what one says of its videos.
    Channel,
    /// A network's app.
    App,
    /// A media bank that is on and answers.
    Bank,
    /// ShareAlike licences offered.
    ShareAlike,
    /// A Blender that passed its test.
    Blender,
}

/// The providers that keep the control video Kling reads from a link.
const VIDEO_HOSTS: &[Provider] = &[Provider::BytePlus, Provider::Higgsfield];
/// The providers a voice comes from.
const VOICES: &[Provider] = &[Provider::ElevenLabs, Provider::Gemini];
/// The providers a bridge is made with.
const BRIDGES: &[Provider] = &[
    Provider::Kling,
    Provider::Higgsfield,
    Provider::HiggsfieldPlan,
];
/// The providers clips are made with.
const CLIPS: &[Provider] = &[
    Provider::Gemini,
    Provider::Higgsfield,
    Provider::HiggsfieldPlan,
    Provider::Kling,
    Provider::BytePlus,
];

/// `Claude` stands for whoever writes the text, as in the key checks.
fn key_of(provider: Provider) -> Lack {
    match provider {
        Provider::Claude => Lack::Writer,
        provider => Lack::Key(provider),
    }
}

fn block_lacks(block: UploadBlock) -> Option<Lack> {
    match block {
        UploadBlock::NotConnected | UploadBlock::ReconnectNeeded => Some(Lack::Account),
        _ => None,
    }
}

impl Text {
    fn lacks(self) -> Option<Lack> {
        Some(match self {
            Text::ScriptMissingKey
            | Text::CheckMissingKey
            | Text::VersionMissingKey
            | Text::PerformedMissingClaudeKey
            | Text::SceneChatMissingKey
            | Text::ScenesMissingClaudeKey
            | Text::LookMissingClaudeKey
            | Text::MusicPromptMissingKey
            | Text::MetadataMissingKey
            | Text::ThumbnailWriteMissingKey
            | Text::ChaptersMissingKey
            | Text::ConceptMissingClaudeKey
            | Text::StyleWritingMissingKey
            | Text::ReviewMissingKey
            | Text::CaptionsNoKey
            | Text::HighlightsMissingKey
            | Text::PartNoWriterKey => Lack::Writer,
            Text::ThemesMissingKey(provider)
            | Text::AdAnglesMissingKey(provider)
            | Text::CutsMissingKey(provider) => key_of(provider),
            Text::VoiceSampleMissingKey(provider)
            | Text::PartNoVoiceKey(provider)
            | Text::VideoModelsNeedsKey(provider) => Lack::Key(provider),
            Text::CustomMissingKey(writer) => Lack::Key(writer.provider()),
            Text::CheckerMissingKey(checker) => Lack::KeyOrChoice(checker.provider()),
            Text::ResearchMissingKey | Text::MetricsMissingKey => Lack::Key(Provider::YouTubeData),
            Text::NarrationMissingKey
            | Text::MusicTrackMissingKey
            | Text::SoundNoKey
            | Text::ReadingMissingElevenLabs => Lack::Key(Provider::ElevenLabs),
            Text::NarrationCheckMissingElevenLabs => Lack::KeyOrChoice(Provider::ElevenLabs),
            Text::NarrationMissingGeminiKey
            | Text::ScenesMissingGeminiKey
            | Text::LookMissingImageKey
            | Text::MusicTrackMissingGeminiKey
            | Text::ThumbnailDrawMissingKey
            | Text::ConceptMissingImageKey
            | Text::WorldPictureMissingKey
            | Text::ReferenceVideoMissingKey
            | Text::ReadingMissingGoogle
            | Text::HighlightsMissingGemini => Lack::Key(Provider::Gemini),
            Text::NarrationCheckMissingGoogle | Text::CaptureMissingGeminiKey => {
                Lack::KeyOrChoice(Provider::Gemini)
            }
            Text::PerformedMissingHiggsfieldKey | Text::ScenesMissingHiggsfieldKey => {
                Lack::Key(Provider::Higgsfield)
            }
            Text::ScenesMissingHiggsfieldPlan => Lack::Key(Provider::HiggsfieldPlan),
            Text::PerformedMissingBytePlusKey | Text::ScenesMissingBytePlusKey => {
                Lack::Key(Provider::BytePlus)
            }
            Text::PerformedMissingKlingKey | Text::ScenesMissingKlingKey => {
                Lack::Key(Provider::Kling)
            }
            Text::PictureMissingOpenAiKey => Lack::Key(Provider::OpenAi),
            Text::ReferenceVideoMissingOpenAiKey => {
                Lack::KeyOrChoice(VideoAnalysisProvider::OpenAi.provider())
            }
            Text::ClaudePlanResearchNeedsKey => Lack::Key(Provider::Claude),
            Text::ClaudeRoutePlanNeedsCheck => Lack::Key(Provider::ClaudePlan),
            Text::OpenAiRoutePlanNeedsSignIn => Lack::Key(Provider::ChatGptPlan),
            Text::GoogleRoutePlanNotReady => Lack::Key(Provider::GooglePlan),
            Text::PerformedBlocked(PerformedBlock::NoVideoHost) => Lack::OneOf(VIDEO_HOSTS),
            Text::VoicesMissingKey | Text::VoiceFlagExplanation(VoiceFlag::Unchecked) => {
                Lack::OneOf(VOICES)
            }
            Text::EditorBridgeNoModel => Lack::OneOf(BRIDGES),
            Text::VideoModelsNoClipKey => Lack::OneOf(CLIPS),
            Text::SheetMissingKey | Text::DossierMissingKey => Lack::Research,
            Text::CustomWriterGone | Text::VideoModelsOff | Text::PresetsOnV4 => Lack::Choice,
            Text::PrivacyNotAccepted | Text::PostingBlock(PostBlock::Privacy) => Lack::Privacy,
            Text::UploadBlocked(block) | Text::PostingBlock(PostBlock::Upload(block)) => {
                return block_lacks(block);
            }
            Text::NarrationVoiceFlagged(_)
            | Text::SoundNarratorsNone
            | Text::PerformedBlocked(PerformedBlock::NoLook | PerformedBlock::NoVerifiedLikeness) => {
                Lack::Narrator
            }
            Text::NarrationNoPersona
            | Text::VersionNoChannel
            | Text::AdAnglesMissing(AdAnglesMissing::Channel) => Lack::Channel,
            Text::PostingNoAccounts
            | Text::RenderFileOnly
            | Text::ExportFileOnly
            | Text::RetentionNone
            | Text::PublicationConnectForMetrics
            | Text::PublicationReconnectForMetrics
            | Text::PerformanceOwnerNotConnected
            | Text::PerformanceOwnerReconnect
            | Text::UploadFailureReconnect => Lack::Account,
            Text::ConnectionNeedsAppCredentials(_)
            | Text::SignInFailure(_, SignInFailureKind::ClientRejected) => Lack::App,
            Text::PoolNoBanks
            | Text::PoolNoBanksOn
            | Text::PoolBankFailed(BankFailure::NoKey | BankFailure::KeyRefused) => Lack::Bank,
            Text::PoolNotOffered | Text::PoolHidden | Text::PoolHiddenOne => Lack::ShareAlike,
            Text::ThreeDNeedsTest | Text::ThreeDCardFailed | Text::ThreeDNotDrawnBlender => {
                Lack::Blender
            }
            _ => return None,
        })
    }

    /// Whether it says that something of another place is missing, so that
    /// it takes the button that goes there.
    pub fn has_way_out(self) -> bool {
        self.lacks().is_some()
    }
}

impl Bardo {
    /// The buttons that stand by `text`, the first the shortest way: none
    /// for a text that refuses nothing, or that another place cannot help.
    pub fn ways_out(&self, text: Text) -> Vec<WayOut> {
        match text.lacks() {
            None => Vec::new(),
            Some(Lack::Writer) => vec![self.writer_key()],
            Some(Lack::Key(provider)) => vec![WayOut::Key(provider)],
            Some(Lack::KeyOrChoice(provider)) => vec![WayOut::Key(provider), WayOut::Work],
            Some(Lack::OneOf(_)) => vec![WayOut::Keys],
            Some(Lack::Research) => {
                let research = self.ai_choice().research.provider();
                vec![if self.app_key_saved(research) {
                    self.writer_key()
                } else {
                    WayOut::Key(research)
                }]
            }
            Some(Lack::Choice) => vec![WayOut::Work],
            Some(Lack::Privacy) => vec![WayOut::About],
            Some(Lack::Account) => vec![WayOut::Accounts],
            Some(Lack::Narrator) => vec![WayOut::Narrators],
            Some(Lack::Channel) => vec![WayOut::Channels],
            Some(Lack::App) => vec![WayOut::Networks],
            Some(Lack::Bank) => vec![WayOut::Banks],
            Some(Lack::ShareAlike) => vec![WayOut::Dossier],
            Some(Lack::Blender) => vec![WayOut::ThreeD],
        }
    }

    /// The buttons that stand by how a run ahead ended: for the key its
    /// next step lacks, and for the posts it left out. Each once, and none
    /// for what is there by now.
    pub fn run_ways_out(&self, view: &RunView) -> Vec<WayOut> {
        let halt = match &view.run.state {
            RunState::Halted(halt) => self.step_ways_out(halt),
            _ => Vec::new(),
        };
        let posts = self
            .run_post_refusals(&view.run, view.job.as_deref())
            .into_iter()
            .filter(|text| !self.is_over(*text))
            .flat_map(|text| self.ways_out(text));
        let mut ways: Vec<WayOut> = Vec::new();
        for way in halt.into_iter().chain(posts) {
            if !ways.contains(&way) {
                ways.push(way);
            }
        }
        ways
    }

    /// The buttons to what the step a run ahead halted at lacks.
    pub fn step_ways_out(&self, halt: &RunHalt) -> Vec<WayOut> {
        let provider = match &halt.reason {
            HaltReason::MissingKey { provider } | HaltReason::CheckerNoKey { provider } => {
                provider.0
            }
            HaltReason::CheckerGone { .. } => return vec![WayOut::Work],
            _ => return Vec::new(),
        };
        if self.app_key_saved(provider) {
            return Vec::new();
        }
        let mut ways = vec![WayOut::Key(provider)];
        if matches!(halt.reason, HaltReason::CheckerNoKey { .. }) {
            ways.push(WayOut::Work);
        }
        ways
    }

    /// The button that stands by why a batch's video stopped.
    pub fn halt_way_out(&self, halt: &MakingHalt) -> Option<WayOut> {
        match halt {
            MakingHalt::MissingKey { provider, .. } if !self.app_key_saved(provider.0) => {
                Some(WayOut::Key(provider.0))
            }
            _ => None,
        }
    }

    /// The row of who writes the text: the video's writer while a screen
    /// draws that video.
    pub fn writer_key(&self) -> WayOut {
        WayOut::Key(self.ai_choice().text.provider())
    }

    /// Whether what `text` lacked is there now, though a screen still holds
    /// the refusal. The app's own keys are what counts: every project falls
    /// back on them, so a refusal is never taken for over while it stands.
    pub fn is_over(&self, text: Text) -> bool {
        let writes = || self.key_state_for(None, Provider::Claude) != KeyState::NotSet;
        match text.lacks() {
            Some(Lack::Writer) => writes(),
            Some(Lack::Key(provider) | Lack::KeyOrChoice(provider)) => match provider {
                // A plan is ready once it is checked, which its own screen
                // follows.
                Provider::ClaudePlan | Provider::ChatGptPlan | Provider::GooglePlan => false,
                provider => self.app_key_saved(provider),
            },
            Some(Lack::OneOf(providers)) => {
                (providers.iter()).any(|provider| self.app_key_saved(*provider))
            }
            Some(Lack::Research) => {
                self.app_key_saved(self.ai_choice().research.provider()) && writes()
            }
            Some(Lack::Privacy) => self.profile.accepted_privacy(),
            // A test that passed before a drawing failed solves nothing.
            Some(Lack::Blender) => {
                text != Text::ThreeDNotDrawnBlender && self.blender.may_draw().is_ok()
            }
            Some(
                Lack::Choice
                | Lack::Account
                | Lack::Narrator
                | Lack::Channel
                | Lack::App
                | Lack::Bank
                | Lack::ShareAlike,
            )
            | None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use bardo_domain::{TextProvider, UiLanguage};

    use super::*;
    use crate::i18n::Catalog;
    use crate::i18n::tests::all_texts;
    use crate::scenes::tests::Harness;

    /// The places a refusal used to name, in each language.
    const PLACES: [(UiLanguage, &[&str]); 2] = [
        (
            UiLanguage::EnUs,
            &[
                "Settings",
                "Accounts",
                "Who does the work",
                "Keys and plans",
                "Narrators screen",
                "in Narrators",
                "Channels screen",
                "under Channels",
                "Channels and accounts",
            ],
        ),
        (
            UiLanguage::PtBr,
            &[
                "Configurações",
                "Contas",
                "Quem faz o trabalho",
                "Chaves e planos",
                "tela Narradores",
                "em Narradores",
                "tela Canais",
                "em Canais",
                "Canais e contas",
            ],
        ),
    ];

    fn names_a_place(language: UiLanguage, text: &str) -> bool {
        let (_, places) = PLACES
            .iter()
            .find(|(of, _)| *of == language)
            .expect("its places are listed");
        let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        places.iter().any(|place| {
            text.match_indices(place).any(|(at, _)| {
                !letter(text[..at].chars().next_back())
                    && !letter(text[at + place.len()..].chars().next())
            })
        })
    }

    #[test]
    fn a_text_that_names_a_place_is_no_refusal() {
        let mut used = BTreeSet::new();
        let mut stray = Vec::new();
        for language in UiLanguage::ALL {
            let strings = Catalog::load(language).strings;
            for (key, text) in strings.iter() {
                if !names_a_place(language, text) {
                    continue;
                }
                let line = NAMES_A_PLACE
                    .iter()
                    .flat_map(|(_, keys)| *keys)
                    .find(|line| {
                        key == *line || (line.ends_with(['.', '_']) && key.starts_with(**line))
                    });
                match line {
                    Some(line) => {
                        used.insert(*line);
                    }
                    None => stray.push(format!("{language} {key}: {text}")),
                }
            }
        }
        assert!(
            stray.is_empty(),
            "say what is missing and stop, and give the text its button in Text::lacks:\n{}",
            stray.join("\n")
        );
        for line in NAMES_A_PLACE.iter().flat_map(|(_, keys)| *keys) {
            assert!(used.contains(line), "{line} needs no line here");
        }
    }

    /// Texts that name a place of the app and take no button, each for its
    /// reason. A new refusal does not go here: it says what is missing and
    /// gets its way out in `Text::lacks`.
    const NAMES_A_PLACE: &[(&str, &[&str])] = &[
        (
            "the name of a place, or of a file",
            &[
                "nav.",
                "settings.",
                "settings_file.",
                "tour.backup.settings_file.",
                "highlight.post.accounts",
                "loose.copy_from",
                "network_accounts.title",
                "projects.summary.settings_title",
            ],
        ),
        (
            "a button that goes there",
            &[
                "way_out.",
                "connection.open_settings",
                "pool.open_banks",
                "index_leads.open_keys",
                "appearance.panel_all",
                "update.notes_open_about",
            ],
        ),
        (
            "a card of a tour, or what the control it lights does",
            &["tour.", "pointer_body."],
        ),
        (
            "a job's error, which has its actions where the job is shown",
            &["job.failure."],
        ),
        (
            "stands in Settings, by what it speaks of",
            &["provider.", "project_keys.", "scenes.custom.browser."],
        ),
        (
            "says where a choice comes from, and refuses nothing",
            &[
                "about.dev_copy",
                "capture.steps",
                "channels.research_depth_as_settings",
                "channel.persona_hint",
                "channel.picture_model_default",
                "channel.picture_model_hint",
                "channel.text_model_hint",
                "checker.about",
                "excerpts.hint",
                "graphics.propose_custom_hint",
                "graphics.propose_custom_hint_plan",
                "metrics.reach_hint",
                "pacing.basis_",
                "styles.reference.start_hint",
                "styles.reference.start_hint_one",
                "video_models.hint",
                "video_models.off_note",
            ],
        ),
        (
            "an option of a menu, whose line holds no button",
            &["ai_providers.picture_needs_key"],
        ),
        (
            "the step of the first steps, whose row is the button",
            &["first_steps.ai_not_chosen"],
        ),
        (
            "the word, not the place: a network's own settings, or accounts",
            &[
                "ad_publishing.sponsors.label",
                "delete.project_hint",
                "disclosure.how.instagram_reels",
            ],
        ),
        (
            "what an import leaves out, before there is anything to connect",
            &["package_import.hint"],
        ),
        (
            "says that keys are not written there",
            &["description.error.literal_key"],
        ),
        (
            "what is left to do by hand, on the network's own site",
            &["connection.disconnected_credentials_refused"],
        ),
    ];

    /// The sentences that ask for a key and are no refusal of their own,
    /// for what stands around them brings the button.
    const ASKS_WITH_ITS_OWN_BUTTON: &[(&str, &[&str])] = &[
        (
            "names a provider the text does not hold: `said_key`, `to_key`",
            &[
                "ai_providers.needs_key",
                "highlight.batch.no_key_",
                "run_ahead.extra_no_key",
            ],
        ),
        (
            "why a run ahead or a batch's video stopped: `run_ways_out`, `halt_way_out`",
            &["highlight.batch.missing_key.", "run_ahead.advice."],
        ),
        (
            "stands on the key's own row",
            &["provider_keys.", "banks.key_save"],
        ),
    ];

    #[test]
    fn a_text_that_asks_for_a_key_has_a_button() {
        let catalog = Catalog::load(UiLanguage::EnUs);
        let mut stray = Vec::new();
        for text in all_texts().into_iter().filter(|text| !text.has_way_out()) {
            let (key, says) = (text.key(), catalog.format(text, &[]));
            let asks = says.contains("Save") && says.contains("key");
            let known = (ASKS_WITH_ITS_OWN_BUTTON.iter())
                .chain(NAMES_A_PLACE)
                .flat_map(|(_, keys)| *keys)
                .any(|line| key.starts_with(line));
            if asks && !known {
                stray.push(format!("{key}: {says}"));
            }
        }
        assert!(stray.is_empty(), "{}", stray.join("\n"));
    }

    #[test]
    fn a_refusal_leaves_the_place_to_its_button() {
        let mut refusals = 0;
        for language in UiLanguage::ALL {
            let catalog = Catalog::load(language);
            for text in all_texts().into_iter().filter(|text| text.has_way_out()) {
                refusals += 1;
                let says = catalog.format(text, &[]);
                assert!(!names_a_place(language, &says), "{text:?}: {says}");
            }
        }
        assert!(refusals > 100, "only {refusals} refusals are read");
    }

    #[test]
    fn every_refusal_has_a_button_with_a_name_and_a_place() {
        let h = Harness::new();
        let app = h.start();
        for text in all_texts().into_iter().filter(|text| text.has_way_out()) {
            let ways = app.ways_out(text);
            assert!(!ways.is_empty(), "{text:?}");
            let codes: BTreeSet<_> = ways.iter().map(|way| way.code()).collect();
            assert_eq!(
                codes.len(),
                ways.len(),
                "{text:?} has the same button twice"
            );
            for way in ways {
                assert!(!app.text(way.label()).is_empty());
                if let WayOut::Key(_) = way {
                    assert_eq!(way.place(), GuidePlace::Settings(SettingsTab::Keys));
                }
            }
        }
        assert!(app.ways_out(Text::AppName).is_empty());
    }

    #[test]
    fn a_missing_key_leads_to_the_row_of_its_provider() {
        let h = Harness::new();
        let mut app = h.start();
        let to = |app: &Bardo, text| app.ways_out(text);
        assert_eq!(
            to(&app, Text::ScriptMissingKey),
            [WayOut::Key(Provider::Claude)]
        );
        assert_eq!(
            to(&app, Text::NarrationMissingKey),
            [WayOut::Key(Provider::ElevenLabs)]
        );
        assert_eq!(
            to(&app, Text::ScenesMissingGeminiKey),
            [WayOut::Key(Provider::Gemini)]
        );
        // Who hears it can be another, so the choice is a way out too.
        assert_eq!(
            to(&app, Text::NarrationCheckMissingGoogle),
            [WayOut::Key(Provider::Gemini), WayOut::Work]
        );
        // The writer is whoever is picked.
        app.save_provider_key(Provider::OpenAi, "sk-test-key-0001")
            .unwrap();
        app.set_text_provider(TextProvider::OpenAi).unwrap();
        for text in [
            Text::ScriptMissingKey,
            Text::CheckMissingKey,
            Text::VersionMissingKey,
            Text::ThemesMissingKey(Provider::Claude),
        ] {
            assert_eq!(to(&app, text), [WayOut::Key(Provider::OpenAi)], "{text:?}");
        }
    }

    #[test]
    fn a_refusal_is_over_once_its_key_is_saved() {
        let h = Harness::new();
        let mut app = h.start();
        for (text, provider) in [
            (Text::ScriptMissingKey, Provider::Claude),
            (Text::NarrationMissingKey, Provider::ElevenLabs),
            (Text::ScenesMissingGeminiKey, Provider::Gemini),
        ] {
            let _ = app.remove_provider_key(provider);
            let any = [Provider::ElevenLabs, Provider::Gemini];
            let voices = any.into_iter().any(|provider| app.app_key_saved(provider));
            // Any one of its keys will do.
            assert_eq!(app.is_over(Text::VoicesMissingKey), voices);
            assert!(!app.is_over(text), "{text:?}");
            app.save_provider_key(provider, "test-key-0001").unwrap();
            assert!(app.is_over(text), "{text:?}");
        }
        // What the app cannot tell is never taken for solved, nor is a text
        // that refuses nothing.
        for text in [
            Text::PostingNoAccounts,
            Text::GoogleRoutePlanNotReady,
            Text::AppName,
        ] {
            assert!(!app.is_over(text), "{text:?}");
        }
    }

    #[test]
    fn the_privacy_refusal_is_over_once_it_is_accepted() {
        let h = Harness::new();
        let mut app = h.start();
        app.profile.privacy = None;
        assert!(!app.is_over(Text::PrivacyNotAccepted));
        app.accept_privacy_policy().unwrap();
        assert!(app.is_over(Text::PrivacyNotAccepted));
    }
}
