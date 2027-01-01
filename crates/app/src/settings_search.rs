//! The search over Settings (issue #906): every option by the name it has
//! on screen, with the place that holds it. The list is written here and
//! not read off the screen, so an option can be found before its place was
//! ever drawn; a test in the UI crate fails when a place draws an option
//! this list does not have.

use bardo_domain::{
    BankCode, ExcerptLimit, GuideRendererId, HelpModel, Network, Provider, TextProvider,
};

use crate::guide::fold;
use crate::{Bardo, SettingsTab, Text};

/// One thing that can be set, or a group that says something, by the name
/// it has in its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsOption {
    pub tab: SettingsTab,
    /// As the place writes it: what the search leads to is found by it.
    pub name: String,
    /// What else it answers to: what a key is for, what a choice does.
    pub about: Option<String>,
}

/// What a search found: a place, or an option in one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsHit {
    pub tab: SettingsTab,
    /// `None` for the place itself.
    pub option: Option<String>,
}

/// How well a name answers, best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    /// The name starts with what was typed.
    Starts,
    /// A word of the name does.
    Word,
    /// It is somewhere in the name.
    Inside,
    /// It takes the words of the place, or of what the option is for.
    Around,
}

/// The options with a fixed name, by place, each with what else it
/// answers to.
fn written(tab: SettingsTab) -> Vec<(Text, Vec<Text>)> {
    let named =
        |texts: &[Text]| -> Vec<_> { texts.iter().map(|text| (*text, Vec::new())).collect() };
    let told = |texts: &[(Text, Text)]| {
        texts
            .iter()
            .map(|(name, about)| (*name, vec![*about]))
            .collect::<Vec<_>>()
    };
    match tab {
        SettingsTab::Appearance => {
            let mut options = named(&[Text::AppearanceStyle, Text::AppearanceMode]);
            options.push((
                Text::AppearanceTheme,
                vec![Text::AppearanceLight, Text::AppearanceDark],
            ));
            options.extend(named(&[
                Text::AppearanceAccent,
                Text::AppearanceDensity,
                Text::AppearanceSize,
                Text::AppearanceSidebar,
                Text::AppearanceStartScreen,
                Text::AppearanceScenesView,
                Text::AppearanceChatPlacement,
            ]));
            options
        }
        SettingsTab::Language => vec![
            (Text::UiLanguageLabel, Vec::new()),
            (
                Text::HelpModelTitle,
                HelpModel::ALL.map(Text::HelpModelName).to_vec(),
            ),
            (Text::ToursSettingTitle, Vec::new()),
        ],
        SettingsTab::Storage => named(&[Text::BaseFolderLabel]),
        SettingsTab::Backup => named(&[
            Text::BackupTitle,
            Text::BackupAutomaticTitle,
            Text::BackupRestoreTitle,
            Text::SettingsFileTitle,
        ]),
        SettingsTab::About => named(&[
            Text::UpdatesTitle,
            Text::PrivacyTitle,
            Text::AboutFfmpegTitle,
            Text::AboutNoticesTitle,
            Text::AboutDiagnosticsTitle,
            Text::TestJobsTitle,
        ]),
        SettingsTab::Keys => named(&[Text::ProviderKeysTitle, Text::PlansTitle]),
        SettingsTab::Work => {
            // The main model shows only for a provider with two of them.
            let mut options = vec![(
                Text::TextProviderLabel,
                vec![Text::TextProviderHint, Text::TextModelLabel],
            )];
            options.extend(told(&[
                (Text::TextModelLabel, Text::TextModelHint),
                (Text::SceneWritingLabel, Text::SceneWritingHint),
                (Text::ResearchProviderLabel, Text::ResearchProviderHint),
                (Text::DecisionEngineLabel, Text::DecisionEngineHint),
                (Text::PictureModelLabel, Text::PictureModelHint),
                (Text::ModelsPerVideoLabel, Text::ModelsPerVideoHint),
                (
                    Text::TranscriptionProviderLabel,
                    Text::TranscriptionProviderHint,
                ),
                (
                    Text::VideoAnalysisProviderLabel,
                    Text::VideoAnalysisProviderHint,
                ),
                (Text::SettingsAnalysisLimit, Text::SettingsAnalysisLimitHint),
                (Text::ClaudeRouteLabel, Text::ClaudeRouteHint),
                (Text::GoogleRouteLabel, Text::GoogleRouteHint),
            ]));
            // A model is picked in these too, whatever they are called.
            options.extend(
                [
                    (Text::CheckerLabel, Text::CheckerHint),
                    (Text::NarrationModelLabel, Text::NarrationModelHint),
                ]
                .map(|(name, hint)| (name, vec![hint, Text::TextModelLabel])),
            );
            if crate::CHATGPT_PLAN_ROUTE_ON {
                options.extend(told(&[(Text::OpenAiRouteLabel, Text::OpenAiRouteHint)]));
            }
            options.extend(named(&[Text::PictureReviewModelTitle]));
            options
        }
        SettingsTab::Checks => {
            // The two thresholds have one name in some languages: each
            // check answers to it, and is where its number stands.
            let mut options = told(&[(Text::SettingsReuse, Text::SettingsReuseThreshold)]);
            options.extend(named(&[Text::SettingsExcerpts]));
            options.extend(
                ExcerptLimit::ALL.map(|limit| (Text::SettingsExcerptLimit(limit), Vec::new())),
            );
            options.extend(told(&[(
                Text::SettingsVariety,
                Text::SettingsVarietyThreshold,
            )]));
            options.extend(named(&[
                Text::SettingsVarietyLookBack,
                Text::SettingsPacing,
                Text::SettingsPacingShort,
                Text::SettingsPacingLong,
            ]));
            options
        }
        SettingsTab::Dossier => named(&[
            Text::SettingsResearchDepth,
            Text::SettingsIndexLeadsTitle,
            Text::SettingsLicencesTitle,
            Text::ReviewModelTitle,
            Text::SettingsDossierChannelsTitle,
            Text::SettingsDossierSentTitle,
        ]),
        SettingsTab::MediaBanks => named(&[
            Text::BanksTitle,
            Text::CustomBanksTitle,
            Text::BanksSentTitle,
        ]),
        SettingsTab::MotionGuides => {
            let mut options = vec![Text::GuideRenderersTitle, Text::GuideDefaultLabel];
            options.extend(GuideRendererId::ALL.map(|renderer| match renderer {
                GuideRendererId::Rust => Text::GuideRendererRust,
                GuideRendererId::Cpp => Text::GuideRendererCpp,
            }));
            named(&options)
        }
        SettingsTab::CustomScenes => named(&[
            Text::BrowsersTitle,
            Text::BrowserChoice,
            Text::BrowsersFound,
        ]),
        // Which Blender and what it draws with show once one is found.
        SettingsTab::ThreeD => vec![(
            Text::BlenderTitle,
            vec![Text::BlenderChoice, Text::BlenderDeviceTitle],
        )],
        SettingsTab::Networks => {
            let mut options = named(&[Text::AppCredentialsTitle]);
            options.extend(Network::sign_in_networks().map(|network| {
                (
                    Text::AppCredentialsName(network),
                    vec![Text::ClientId(network), Text::ClientSecret(network)],
                )
            }));
            options
        }
        SettingsTab::Publishing => named(&[Text::AgentTitle]),
        SettingsTab::Metrics => named(&[Text::MetricsSettingLabel]),
        // Its keys are the providers' again, and it needs an open project:
        // the place itself is what the search finds.
        SettingsTab::Project => Vec::new(),
    }
}

impl Bardo {
    /// Every option of Settings by the name it has on screen, in the order
    /// of the list of places.
    pub fn settings_options(&self) -> Vec<SettingsOption> {
        let mut options = Vec::new();
        for tab in SettingsTab::ALL.into_iter() {
            options.extend(
                written(tab)
                    .into_iter()
                    .filter(|(name, _)| *name != Text::TextModelLabel || self.picks_main_model())
                    .map(|(name, about)| SettingsOption {
                        tab,
                        name: self.text(name).into_owned(),
                        about: (!about.is_empty()).then(|| {
                            let about: Vec<_> =
                                about.into_iter().map(|text| self.text(text)).collect();
                            about.join(" ")
                        }),
                    }),
            );
            match tab {
                SettingsTab::Keys => options.extend(self.key_rows().map(|provider| {
                    SettingsOption {
                        tab,
                        name: self.text(Text::ProviderName(provider)).into_owned(),
                        about: Some(
                            [
                                Text::ProviderBrief(provider),
                                Text::ProviderPurpose(provider),
                            ]
                            .map(|text| self.text(text))
                            .join(" "),
                        ),
                    }
                })),
                SettingsTab::MediaBanks => {
                    options.extend(BankCode::ALL.into_iter().map(|bank| SettingsOption {
                        tab,
                        name: bank.name().to_owned(),
                        about: Some(self.text(Text::BankAbout(bank)).into_owned()),
                    }))
                }
                _ => {}
            }
        }
        options
    }

    /// Whether the provider who writes the text has a main model to pick:
    /// Claude's is set by Bardo.
    pub fn picks_main_model(&self) -> bool {
        let text = self.ai_choice().text;
        text != TextProvider::Claude && crate::main_models(text).len() > 1
    }

    /// The providers with a row in Settings › Keys and plans: those with a
    /// key, then the plans.
    fn key_rows(&self) -> impl Iterator<Item = Provider> {
        self.provider_keys()
            .into_iter()
            .map(|key| key.provider)
            .chain(self.plans().into_iter().map(|plan| plan.provider))
            .chain([Provider::ClaudePlan, Provider::GooglePlan])
    }

    /// The places and options `typed` names, best first: every word typed
    /// has to be in the option's name, its place's or what it is for, and
    /// accents and capitals do not count. Nothing typed finds nothing.
    pub fn find_settings(&self, typed: &str) -> Vec<SettingsHit> {
        let words = words(typed);
        if words.is_empty() {
            return Vec::new();
        }
        let around = |tab: SettingsTab| {
            format!(
                "{} {}",
                self.text(tab.label()),
                self.text(tab.group().label())
            )
        };
        let places = SettingsTab::ALL.into_iter().filter_map(|tab| {
            let name = self.text(tab.label());
            let fit = fit(&words, &name, "")?;
            Some((fit, SettingsHit { tab, option: None }))
        });
        let options = self.settings_options().into_iter().filter_map(|option| {
            let mut more = around(option.tab);
            if let Some(about) = &option.about {
                more.push(' ');
                more.push_str(about);
            }
            let fit = fit(&words, &option.name, &more)?;
            Some((
                fit,
                SettingsHit {
                    tab: option.tab,
                    option: Some(option.name),
                },
            ))
        });
        let mut hits: Vec<(Fit, SettingsHit)> = places.chain(options).collect();
        // Stable: places before options, and both in the list's order.
        hits.sort_by_key(|(fit, _)| *fit);
        hits.into_iter().map(|(_, hit)| hit).collect()
    }
}

fn words(text: &str) -> Vec<String> {
    fold(text)
        .into_iter()
        .collect::<String>()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

/// How `typed` fits `name`, `around` being what else counts; `None` when a
/// word is in neither.
fn fit(typed: &[String], name: &str, around: &str) -> Option<Fit> {
    let name: String = fold(name).into_iter().collect();
    let whole = typed.join(" ");
    if name.starts_with(&whole) {
        return Some(Fit::Starts);
    }
    let name_words: Vec<&str> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    if typed
        .iter()
        .all(|word| name_words.iter().any(|in_name| in_name.starts_with(word)))
    {
        return Some(Fit::Word);
    }
    if typed.iter().all(|word| name.contains(word.as_str())) {
        return Some(Fit::Inside);
    }
    let around: String = fold(around).into_iter().collect();
    // A word of the text starts with it: "ai" is not in "explain".
    let around: Vec<&str> = around
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    typed
        .iter()
        .all(|word| {
            name.contains(word.as_str()) || around.iter().any(|other| other.starts_with(word))
        })
        .then_some(Fit::Around)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bardo_domain::UiLanguage;
    use bardo_storage::{Database, MemorySecretStore};

    use super::*;
    use crate::{Repositories, testing};

    fn bardo(language: UiLanguage) -> Bardo {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let repositories = Repositories::shared(db, Arc::new(MemorySecretStore::default()));
        let mut bardo = Bardo::start(repositories, testing::providers(), None).unwrap();
        bardo.set_ui_language(language).unwrap();
        bardo
    }

    fn first(bardo: &Bardo, typed: &str) -> (SettingsTab, String) {
        let hit = bardo.find_settings(typed).into_iter().next();
        let hit = hit.unwrap_or_else(|| panic!("{typed:?} finds nothing"));
        (hit.tab, hit.option.unwrap_or_default())
    }

    #[test]
    fn a_name_finds_its_option_and_its_place() {
        let bardo = bardo(UiLanguage::EnUs);
        assert_eq!(
            first(&bardo, "dens"),
            (SettingsTab::Appearance, "Density".to_owned())
        );
        assert_eq!(
            first(&bardo, "eleven"),
            (SettingsTab::Keys, "ElevenLabs".to_owned())
        );
        assert_eq!(
            first(&bardo, "claude route"),
            (SettingsTab::Work, "Claude route".to_owned())
        );
        // A place, by its own name.
        assert_eq!(
            bardo.find_settings("storage").first(),
            Some(&SettingsHit {
                tab: SettingsTab::Storage,
                option: None
            })
        );
    }

    #[test]
    fn accents_and_capitals_do_not_count() {
        let bardo = bardo(UiLanguage::PtBr);
        assert_eq!(first(&bardo, "MOTOR DE DECISAO").0, SettingsTab::Work);
        assert_eq!(first(&bardo, "aparencia").0, SettingsTab::Appearance);
    }

    #[test]
    fn what_a_key_is_for_finds_it_after_the_names() {
        let bardo = bardo(UiLanguage::EnUs);
        let hits = bardo.find_settings("voices");
        assert!(
            hits.iter()
                .any(|hit| hit.option.as_deref() == Some("ElevenLabs")),
            "{hits:?}"
        );
        // The place narrows a name too.
        assert_eq!(first(&bardo, "keys claude").1, "Claude");
    }

    #[test]
    fn a_model_finds_every_choice_of_one() {
        for (language, typed) in [(UiLanguage::EnUs, "model"), (UiLanguage::PtBr, "modelo")] {
            let bardo = bardo(language);
            let hits = bardo.find_settings(typed);
            for text in [
                Text::HelpModelTitle,
                Text::CheckerLabel,
                Text::NarrationModelLabel,
                Text::PictureModelLabel,
            ] {
                let name = bardo.text(text);
                assert!(
                    hits.iter().any(|hit| hit.option.as_deref() == Some(&*name)),
                    "{typed}: {name}"
                );
            }
        }
    }

    #[test]
    fn nothing_typed_and_nonsense_find_nothing() {
        let bardo = bardo(UiLanguage::EnUs);
        assert!(bardo.find_settings("  ").is_empty());
        assert!(bardo.find_settings("xyzzy").is_empty());
    }

    #[test]
    fn an_option_is_listed_once_in_its_place() {
        for language in UiLanguage::ALL {
            let options = bardo(language).settings_options();
            for (ix, option) in options.iter().enumerate() {
                assert!(
                    !options[ix + 1..]
                        .iter()
                        .any(|other| other.tab == option.tab && other.name == option.name),
                    "{language}: {option:?}"
                );
            }
        }
    }
}
