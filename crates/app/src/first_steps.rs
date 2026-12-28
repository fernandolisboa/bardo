//! The first use (issue #902): until the first video exists, the Overview
//! shows the three steps that lead to it (a channel, the AI that does the
//! work, a first idea), each with its state and its one button.
//!
//! What counts as done is what the rest of the app counts: the channel is
//! one of the open project's, and the AI is there once asking for ideas
//! would not be refused for a missing key. That takes who writes the text,
//! by a key or by a plan, and the key of the decision engine that ranks
//! what was written. Which step is next is read from that alone
//! ([`FirstSteps::next`]).

use bardo_domain::{CostPurpose, Provider, TextProvider, UserProfile};

use crate::costs::PlannedCall;
use crate::{AppError, Bardo, KeyState};

/// A step of the first use, in the order they are taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FirstStep {
    Channel,
    Ai,
    Idea,
}

impl FirstStep {
    pub const ALL: [FirstStep; 3] = [FirstStep::Channel, FirstStep::Ai, FirstStep::Idea];
}

/// Where a step stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstStepState {
    Done,
    /// The first one not done: its button leads the screen.
    Next,
    /// After the next one. It can still be taken now.
    Later,
}

/// What asking for a first idea still lacks of the AI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstAi {
    /// Nobody can write yet.
    Nothing,
    /// This one is connected, but the text goes to another, which is not.
    NotChosen(Provider),
    /// The text has its writer; the ideas have nobody to rank them.
    NoRanking { writer: Provider, missing: Provider },
    /// Nothing: this one writes, and the ideas are ranked.
    Ready(Provider),
}

/// The first use as the Overview shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstSteps {
    /// The names of the open project's channels.
    pub channels: Vec<String>,
    pub ai: FirstAi,
    /// The ideas that wait for the user.
    pub ideas: usize,
}

impl FirstSteps {
    /// Whether `step` is done. The idea never is: the video it opens ends
    /// the first use.
    fn done(&self, step: FirstStep) -> bool {
        match step {
            FirstStep::Channel => !self.channels.is_empty(),
            FirstStep::Ai => matches!(self.ai, FirstAi::Ready(_)),
            FirstStep::Idea => false,
        }
    }

    /// The first step not done.
    pub fn next(&self) -> FirstStep {
        FirstStep::ALL
            .into_iter()
            .find(|step| !self.done(*step))
            .unwrap_or(FirstStep::Idea)
    }

    pub fn state(&self, step: FirstStep) -> FirstStepState {
        if self.done(step) {
            FirstStepState::Done
        } else if self.next() == step {
            FirstStepState::Next
        } else {
            FirstStepState::Later
        }
    }

    /// The channel that was made, as the step names it: the first by name,
    /// and how many more there are.
    pub fn channel(&self) -> Option<String> {
        let first = self.channels.first()?;
        Some(match self.channels.len() - 1 {
            0 => first.clone(),
            more => format!("{first} +{more}"),
        })
    }
}

/// What the AI still lacks, from who writes now, which other routes are
/// connected and whether the ideas can be ranked.
fn first_ai(
    writer: Option<Provider>,
    connected: Option<Provider>,
    ranking: Result<(), Provider>,
) -> FirstAi {
    match (writer, connected, ranking) {
        (Some(writer), _, Ok(())) => FirstAi::Ready(writer),
        (Some(writer), _, Err(missing)) => FirstAi::NoRanking { writer, missing },
        (None, Some(connected), _) => FirstAi::NotChosen(connected),
        (None, None, _) => FirstAi::Nothing,
    }
}

impl Bardo {
    /// The steps of the first use, while the Overview shows them: until
    /// the profile's first video, unless the user skipped them. With *No
    /// project* open it shows none: a loose video needs no channel.
    pub fn first_steps(&self) -> Result<Option<FirstSteps>, AppError> {
        if self.profile.first_steps_skipped || self.loose_open() || self.has_a_video()? {
            return Ok(None);
        }
        Ok(Some(FirstSteps {
            channels: self
                .channels()?
                .iter()
                .map(|channel| channel.details.name().to_owned())
                .collect(),
            ai: self.first_ai()?,
            ideas: self.nav_counts()?.ideas,
        }))
    }

    /// Whether a bar stands over the screens: a newer release, the privacy
    /// policy YouTube waits for, or settings to bring in. The welcome
    /// tour's offer waits for it, since the two leave a small window no
    /// room for the screen's own button.
    pub fn bar_over_screens(&self) -> bool {
        self.settings_offer().is_some()
            || self.update_banner().is_some()
            || self.youtube_waits_for_privacy()
    }

    /// Puts the steps away for good (*Skip*), or brings them back (the
    /// guide's link). On failure they stay as they were.
    pub fn skip_first_steps(&mut self, skipped: bool) -> Result<(), AppError> {
        if skipped == self.profile.first_steps_skipped {
            return Ok(());
        }
        let updated = UserProfile {
            first_steps_skipped: skipped,
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        Ok(())
    }

    /// Whether the profile has any video: loose or a channel's, in any
    /// project, archived and posted ones too.
    fn has_a_video(&self) -> Result<bool, AppError> {
        if !self.loose_videos()?.is_empty() {
            return Ok(true);
        }
        for channel in self.all_channels()? {
            if !self.themes.projects(channel.id)?.is_empty() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn first_ai(&self) -> Result<FirstAi, AppError> {
        // Asking for ideas checks the same two keys.
        let there = |provider| self.work_key_state(provider) != KeyState::NotSet;
        let writer = there(Provider::Claude).then(|| {
            self.cost_book
                .routed(&PlannedCall::new(
                    Provider::Claude,
                    CostPurpose::ThemeIdeas,
                    1,
                ))
                .provider
        });
        let engine = self.decision_engine().provider();
        let ranking = if there(engine) { Ok(()) } else { Err(engine) };
        Ok(first_ai(writer, self.connected_route()?, ranking))
    }

    /// A route that could write if it were the one chosen: a plan that was
    /// checked, or the saved key of a text provider.
    fn connected_route(&self) -> Result<Option<Provider>, AppError> {
        let project = self.open_project_id()?;
        let plans = [
            (Provider::ClaudePlan, self.claude_plan_can_be_chosen()),
            (
                Provider::ChatGptPlan,
                self.openai_route().is_some_and(|route| route.plan_ready),
            ),
            (Provider::GooglePlan, self.google_plan_can_be_chosen()),
        ];
        Ok(plans
            .into_iter()
            .find_map(|(plan, ready)| ready.then_some(plan))
            .or_else(|| {
                TextProvider::ALL
                    .into_iter()
                    .map(TextProvider::provider)
                    .find(|key| self.saved_key_state_for(project, *key) != KeyState::NotSet)
            }))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bardo_domain::{ChannelDraft, ProjectDraft};
    use bardo_storage::Database;

    use super::*;
    use crate::place_catalog::PlaceState;
    use crate::{BudgetConsent, LooseVideoDraft, PointerTarget, Repositories, testing};

    const TYPESAFE: &str = "ts-test-key-0123456789";

    fn steps(channels: &[&str], ai: FirstAi) -> FirstSteps {
        FirstSteps {
            channels: channels.iter().map(ToString::to_string).collect(),
            ai,
            ideas: 0,
        }
    }

    fn states(steps: &FirstSteps) -> [FirstStepState; 3] {
        FirstStep::ALL.map(|step| steps.state(step))
    }

    #[test]
    fn one_step_is_next_and_it_is_the_first_not_done() {
        use FirstStepState::{Done, Later, Next};
        let ready = FirstAi::Ready(Provider::Claude);
        assert_eq!(states(&steps(&[], FirstAi::Nothing)), [Next, Later, Later]);
        assert_eq!(
            states(&steps(&["Abyss"], FirstAi::Nothing)),
            [Done, Next, Later]
        );
        // Done out of order, a step stays done and the first is still next.
        assert_eq!(states(&steps(&[], ready)), [Next, Done, Later]);
        assert_eq!(states(&steps(&["Abyss"], ready)), [Done, Done, Next]);
        for unfinished in [
            FirstAi::NotChosen(Provider::OpenAi),
            FirstAi::NoRanking {
                writer: Provider::Claude,
                missing: Provider::TypeSafe,
            },
        ] {
            assert_eq!(states(&steps(&["Abyss"], unfinished)), [Done, Next, Later]);
        }
    }

    #[test]
    fn the_channel_made_is_named_with_how_many_more() {
        let none = FirstAi::Nothing;
        assert_eq!(steps(&[], none).channel(), None);
        assert_eq!(steps(&["Abyss"], none).channel().unwrap(), "Abyss");
        assert_eq!(
            steps(&["Abyss", "Orbit", "Tides"], none).channel().unwrap(),
            "Abyss +2"
        );
    }

    #[test]
    fn the_ai_is_ready_with_a_writer_and_a_ranking() {
        let missing = Err(Provider::TypeSafe);
        let claude = Some(Provider::Claude);
        let openai = Some(Provider::OpenAi);
        assert_eq!(first_ai(None, None, Ok(())), FirstAi::Nothing);
        assert_eq!(
            first_ai(None, openai, missing),
            FirstAi::NotChosen(Provider::OpenAi)
        );
        assert_eq!(
            first_ai(claude, openai, missing),
            FirstAi::NoRanking {
                writer: Provider::Claude,
                missing: Provider::TypeSafe
            }
        );
        assert_eq!(
            first_ai(claude, None, Ok(())),
            FirstAi::Ready(Provider::Claude)
        );
    }

    fn start(db: &Arc<Database>) -> Bardo {
        let repositories = Repositories::shared(
            Arc::clone(db),
            Arc::new(bardo_storage::MemorySecretStore::default()),
        );
        Bardo::start(repositories, testing::providers(), Some("en-US")).unwrap()
    }

    fn fresh() -> Bardo {
        start(&Arc::new(Database::open_in_memory().unwrap()))
    }

    fn channel(app: &Bardo, name: &str) -> bardo_domain::Channel {
        app.create_channel(ChannelDraft {
            name: name.into(),
            niche: "deep sea creatures".into(),
            ..ChannelDraft::default()
        })
        .unwrap()
    }

    fn shown(app: &Bardo) -> FirstSteps {
        app.first_steps().unwrap().expect("the steps show")
    }

    #[test]
    fn a_fresh_install_goes_from_a_channel_to_its_first_video() {
        let mut app = fresh();
        assert_eq!(shown(&app), steps(&[], FirstAi::Nothing));

        let made = channel(&app, "Abyss");
        assert_eq!(shown(&app).channels, ["Abyss"]);

        app.save_provider_key(Provider::Claude, "sk-ant-api03-first-steps-0001")
            .unwrap();
        let no_ranking = FirstAi::NoRanking {
            writer: Provider::Claude,
            missing: Provider::TypeSafe,
        };
        assert_eq!(shown(&app).ai, no_ranking);
        // What the step says is what asking for ideas does.
        let ask = |app: &Bardo| {
            app.suggest_themes(made.id, "deep sea creatures", None, BudgetConsent::Ask)
        };
        assert!(matches!(
            ask(&app),
            Err(crate::ThemeError::MissingKey(Provider::TypeSafe))
        ));

        app.save_provider_key(Provider::TypeSafe, TYPESAFE).unwrap();
        assert_eq!(shown(&app).ai, FirstAi::Ready(Provider::Claude));
        assert_eq!(shown(&app).next(), FirstStep::Idea);
        assert_eq!(shown(&app).ideas, 0);

        let idea = app
            .write_theme(
                made.id,
                "deep sea creatures",
                None,
                "Why squids glow",
                "",
                "",
            )
            .unwrap();
        assert_eq!(shown(&app).ideas, 1);
        app.approve_theme(idea.id).unwrap();
        assert_eq!(app.first_steps().unwrap(), None);
        // Nor in another project, with no channel at all.
        app.create_project(ProjectDraft {
            name: "Cooking".into(),
            ..ProjectDraft::default()
        })
        .unwrap();
        assert_eq!(app.first_steps().unwrap(), None);
    }

    #[test]
    fn a_key_the_text_does_not_go_to_is_not_enough() {
        let mut app = fresh();
        app.save_provider_key(Provider::TypeSafe, TYPESAFE).unwrap();
        assert_eq!(shown(&app).ai, FirstAi::Nothing);
        app.save_provider_key(Provider::OpenAi, "sk-proj-first-steps-0123456789")
            .unwrap();
        assert_eq!(shown(&app).ai, FirstAi::NotChosen(Provider::OpenAi));
        app.set_text_provider(TextProvider::OpenAi).unwrap();
        assert_eq!(shown(&app).ai, FirstAi::Ready(Provider::OpenAi));
    }

    #[test]
    fn a_loose_or_an_archived_video_counts_as_a_video() {
        let app = fresh();
        app.open_loose_videos().unwrap();
        // A loose video needs no channel: no steps with No project open.
        assert_eq!(app.first_steps().unwrap(), None);
        let video = app
            .start_loose_video(LooseVideoDraft {
                title: "Why the Moon drifts away".into(),
                ..LooseVideoDraft::default()
            })
            .unwrap();
        app.archive_video(video.id).unwrap();
        channel(&app, "Abyss");
        assert!(!app.loose_open(), "the channel's project is open");
        assert_eq!(app.first_steps().unwrap(), None);
    }

    #[test]
    fn skipped_they_stay_away_until_the_guide_shows_them() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let mut app = start(&db);
        app.skip_first_steps(true).unwrap();
        assert_eq!(app.first_steps().unwrap(), None);
        let mut again = start(&db);
        assert_eq!(again.first_steps().unwrap(), None);

        // The tours and what else a pointer lights leave them alone.
        let nothing_open = PlaceState {
            project_open: false,
            video_open: false,
        };
        let show = |app: &mut Bardo, code: &str| {
            let target = PointerTarget::parse(code).unwrap();
            app.show_pointer(target, nothing_open, false).unwrap();
        };
        show(&mut again, "overview#overview-ideas");
        assert_eq!(again.first_steps().unwrap(), None);
        show(&mut again, "overview#overview-first-steps");
        assert!(again.first_steps().unwrap().is_some());
        assert_eq!(
            again.pointer().unwrap().body,
            crate::Text::PointerAnchorBody(crate::Control::OverviewFirstSteps)
        );
        assert!(start(&db).first_steps().unwrap().is_some());
    }
}
