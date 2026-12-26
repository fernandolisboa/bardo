//! What the help button's menu says of the screens whose info marks
//! became its sentences (issue #555): Performance, a post's numbers
//! wherever they show, and the dossier with its Media tab. Each sentence
//! is the text an info mark held, offered only while what it explains is
//! on screen; the interface adds the guide section that says more.

use bardo_domain::{Finish, Network};

use crate::{Bardo, PublishedPost, Text};

/// A sentence about a post's numbers: what the info mark beside a
/// figure's label, a value or a chart's title said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetricsHelp {
    /// What engaged views are, and why they lead.
    EngagedViews,
    /// Likes or comments the owner hides.
    Hidden,
    /// A number the network left out, which is not a zero.
    NotReported(Network),
    /// Revenue outside the YouTube Partner Program.
    NotMonetized,
    Rpm,
    Cpm,
    PlaybackCpm,
    /// A Reel's reach.
    Reach,
    /// A Reel's interactions.
    Interactions,
    /// The retention curve.
    Retention,
    /// The curve's steepest drops.
    Drops,
}

impl MetricsHelp {
    /// What the sentence is about, said before it: the figure's label,
    /// or the value as it reads. `None` for a sentence that names its
    /// own subject.
    pub fn name(self) -> Option<Text> {
        Some(match self {
            MetricsHelp::EngagedViews => Text::MetricEngagedViews,
            MetricsHelp::Hidden => Text::MetricHidden,
            MetricsHelp::NotMonetized => Text::MetricNotMonetized,
            MetricsHelp::Rpm => Text::MetricRpm,
            MetricsHelp::Cpm => Text::MetricCpm,
            MetricsHelp::PlaybackCpm => Text::MetricPlaybackCpm,
            MetricsHelp::Reach => Text::MetricReach,
            MetricsHelp::Interactions => Text::MetricInteractions,
            MetricsHelp::Retention => Text::MetricsRetention,
            MetricsHelp::NotReported(_) | MetricsHelp::Drops => return None,
        })
    }

    /// The sentence: the text the info mark held.
    pub fn text(self) -> Text {
        match self {
            MetricsHelp::EngagedViews => Text::MetricEngagedViewsHint,
            MetricsHelp::Hidden => Text::MetricHiddenHint,
            MetricsHelp::NotReported(_) => Text::MetricNotReportedHint,
            MetricsHelp::NotMonetized => Text::MetricNotMonetizedHint,
            MetricsHelp::Rpm => Text::MetricRpmHint,
            MetricsHelp::Cpm => Text::MetricCpmHint,
            MetricsHelp::PlaybackCpm => Text::MetricPlaybackCpmHint,
            MetricsHelp::Reach => Text::MetricReachHint,
            MetricsHelp::Interactions => Text::MetricInteractionsHint,
            MetricsHelp::Retention => Text::MetricsRetentionHint,
            MetricsHelp::Drops => Text::RetentionDropsHint,
        }
    }

    /// The sentences for the numbers `post` shows, in the order the
    /// panel shows what they explain, each once. `drops`: the list of
    /// the curve's drops is drawn under the numbers.
    ///
    /// It follows what the metrics panel draws: the numbers of a YouTube
    /// post anyone can open, or of an Instagram or TikTok post that is on
    /// its network; engaged views and the money with the owner's
    /// numbers; a Reel's own figures; the curve when it has points.
    pub fn of(post: &PublishedPost, drops: bool) -> Vec<MetricsHelp> {
        let mut help: Vec<MetricsHelp> = Vec::new();
        let mut say = |sentence: MetricsHelp| {
            if !help.contains(&sentence) {
                help.push(sentence);
            }
        };
        let publication = &post.publication;
        let network = publication.network();
        let insights = network.reads_insights();
        let numbers = if insights {
            publication.reads_insights()
        } else {
            publication.has_public_metrics()
        };
        if let Some(latest) = post.latest().filter(|_| numbers) {
            let owner = post.latest_owner().and_then(|snapshot| snapshot.owner);
            if owner.is_some() {
                say(MetricsHelp::EngagedViews);
            }
            let missing = if insights {
                MetricsHelp::NotReported(network)
            } else {
                MetricsHelp::Hidden
            };
            let shares = insights && latest.insights.shares.is_none();
            if latest.likes.is_none() || latest.comments.is_none() || shares {
                say(missing);
            }
            if let Some(owner) = owner {
                if owner.money().is_some() {
                    say(MetricsHelp::Rpm);
                    say(MetricsHelp::Cpm);
                    say(MetricsHelp::PlaybackCpm);
                } else {
                    say(MetricsHelp::NotMonetized);
                }
            }
            if network == Network::InstagramReels {
                let reel = &latest.insights;
                say(MetricsHelp::Reach);
                say(MetricsHelp::Interactions);
                if reel.saves.is_none()
                    || reel.reach.is_none()
                    || reel.interactions.is_none()
                    || reel.average_watch.is_none()
                    || reel.watch_time.is_none()
                {
                    say(MetricsHelp::NotReported(network));
                }
            }
        }
        let curve = post
            .retention
            .as_ref()
            .is_some_and(|retention| !retention.curve.is_empty());
        if curve && !insights && publication.has_public_metrics() {
            say(MetricsHelp::Retention);
        }
        if drops {
            say(MetricsHelp::Drops);
        }
        help
    }
}

/// A sentence of the Performance screen's help menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PerformanceHelp {
    /// What the screen shows and where posts are linked: always first.
    About,
    /// What a sync reads and what it uses of each network's allowance:
    /// the mark beside *Sync now*.
    Sync,
    /// How to read the chart of the channel's views, while there is one.
    Chart,
    /// About the numbers of the post on screen.
    Figure(MetricsHelp),
}

impl PerformanceHelp {
    /// The sentences for what Performance shows. `channel`: a channel's
    /// posts are on screen, with where syncing stands over them; `chart`:
    /// so is the chart of its views; `inspected`: the post whose numbers
    /// show beside the list, and whether its drops are listed.
    pub fn of(
        channel: bool,
        chart: bool,
        inspected: Option<(&PublishedPost, bool)>,
    ) -> Vec<PerformanceHelp> {
        let mut help = vec![PerformanceHelp::About];
        if channel {
            help.push(PerformanceHelp::Sync);
            if chart {
                help.push(PerformanceHelp::Chart);
            }
            if let Some((post, drops)) = inspected {
                help.extend(
                    MetricsHelp::of(post, drops)
                        .into_iter()
                        .map(PerformanceHelp::Figure),
                );
            }
        }
        help
    }
}

/// What the Dossier stage has on screen, as far as its help cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DossierPage {
    /// The video cannot be read: the stage's name and why.
    Unavailable,
    /// No dossier yet: the introduction and *Start the dossier*.
    Start,
    Research,
    Entries,
    Media,
}

/// What a started dossier shows now that a sentence of the help
/// explains: each was an info mark beside something not always there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DossierShown {
    /// The Research tab suggests a finish for the cut.
    pub finish: Option<Finish>,
    /// The Research tab shows the open questions.
    pub questions: bool,
    /// The Entries tab offers *Confirm all*.
    pub confirm_all: bool,
    /// An entry on the list offers to be saved to the World.
    pub save_to_world: bool,
}

/// A sentence of the Dossier stage's help menu (#555): what the info
/// mark beside a title or a button said, while that part is on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DossierHelp {
    /// What the stage is for, before a dossier exists.
    About,
    /// What a dossier holds, and that a video goes on without one.
    Optional,
    /// What *Start the dossier* asks.
    Start,
    /// What the marks are.
    Marks,
    /// What the suggested finish does to every picture.
    Finish(Finish),
    /// How the open questions drive the passes.
    Questions,
    /// What the list of runs keeps.
    Runs,
    /// What the list of entries holds and how a typed entry counts: the
    /// mark held the empty list's words, which are false of a full one.
    Entries,
    /// What *Confirm all* leaves waiting.
    ConfirmAll,
    /// What saving a fiction entry to the World does.
    SaveToWorld,
    /// How the media banks are searched.
    Pool,
    /// What the media terms are.
    PoolTerms,
    /// Footage brought in on a declared basis.
    Declared,
    /// Footage imported in the editor.
    OwnFootage,
    /// Credits shown over the footage.
    CreditsOnScreen,
}

impl DossierHelp {
    /// The sentence: the text the info mark held.
    pub fn text(self) -> Text {
        match self {
            DossierHelp::About => Text::DossierInfo,
            DossierHelp::Optional => Text::DossierHint,
            DossierHelp::Start => Text::DossierStartHint,
            DossierHelp::Marks => Text::DossierMarksHint,
            DossierHelp::Finish(finish) => Text::FinishHint(finish),
            DossierHelp::Questions => Text::DossierQuestionsHint,
            DossierHelp::Runs => Text::DossierRunsHint,
            DossierHelp::Entries => Text::DossierEntriesHint,
            DossierHelp::ConfirmAll => Text::DossierConfirmAllInfo,
            DossierHelp::SaveToWorld => Text::DossierSaveWorldHint,
            DossierHelp::Pool => Text::PoolHint,
            DossierHelp::PoolTerms => Text::PoolTermsHint,
            DossierHelp::Declared => Text::DeclaredHint,
            DossierHelp::OwnFootage => Text::OwnFootageHint,
            DossierHelp::CreditsOnScreen => Text::CreditsOnScreenHint,
        }
    }

    /// What the sentence is about, said before it, where the text does
    /// not name it: the suggested finish.
    pub fn name(self) -> Option<Text> {
        match self {
            DossierHelp::Finish(finish) => Some(Text::FinishName(finish)),
            _ => None,
        }
    }

    /// The help menu's sentences for what is on screen, in the order the
    /// stage shows what they explain. The research, the story bible and
    /// the media review keep their info marks, since their clicks spend
    /// money, and have no sentence here.
    pub fn of(page: DossierPage, shown: DossierShown) -> Vec<DossierHelp> {
        let when = |on: bool, sentence: DossierHelp| on.then_some(sentence);
        match page {
            DossierPage::Unavailable => vec![DossierHelp::About],
            DossierPage::Start => vec![DossierHelp::About, DossierHelp::Start],
            DossierPage::Research => {
                let mut help = vec![DossierHelp::Optional, DossierHelp::Marks];
                help.extend(shown.finish.map(DossierHelp::Finish));
                help.extend(when(shown.questions, DossierHelp::Questions));
                help.push(DossierHelp::Runs);
                help
            }
            DossierPage::Entries => {
                let mut help = vec![DossierHelp::Optional, DossierHelp::Entries];
                help.extend(when(shown.confirm_all, DossierHelp::ConfirmAll));
                help.extend(when(shown.save_to_world, DossierHelp::SaveToWorld));
                help
            }
            DossierPage::Media => vec![
                DossierHelp::Optional,
                DossierHelp::PoolTerms,
                DossierHelp::Pool,
                DossierHelp::Declared,
                DossierHelp::OwnFootage,
                DossierHelp::CreditsOnScreen,
            ],
        }
    }
}

impl Bardo {
    /// A help sentence that needs its subject said first: "CPM: Gross
    /// revenue per 1,000 ad impressions."
    fn help_named(&self, name: Option<&str>, text: &str) -> String {
        match name {
            Some(name) => self.text_with(Text::HelpNamed, &[("name", name), ("text", text)]),
            None => text.to_owned(),
        }
    }

    /// A sentence about a post's numbers as the help menu says it, with
    /// the figure it explains named first.
    pub fn metrics_help(&self, help: MetricsHelp) -> String {
        let text = match help {
            MetricsHelp::NotReported(network) => self.text_with(
                help.text(),
                &[("network", &self.text(Text::NetworkName(network)))],
            ),
            _ => self.text(help.text()).into_owned(),
        };
        let name = match help {
            MetricsHelp::NotReported(_) => Some("—".into()),
            _ => help.name().map(|name| self.text(name)),
        };
        self.help_named(name.as_deref(), &text)
    }

    /// A sentence of the Dossier stage's help as the menu says it.
    pub fn dossier_help(&self, help: DossierHelp) -> String {
        let name = help.name().map(|name| self.text(name));
        self.help_named(name.as_deref(), &self.text(help.text()))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::SystemTime;

    use bardo_domain::{
        Earnings, Insights, JobId, MetricsSnapshot, Money, MoneyReport, NetworkAccountId,
        OwnerMetrics, PostLink, PostRetention, ProfileId, Publication, PublicationId,
        PublicationKind, RenderId, RetentionCurve, RetentionPoint, Share, Upload, UploadStatus,
        VideoProjectId, Visibility,
    };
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

    /// A post linked by hand on `network`, not synced yet.
    fn linked(network: Network) -> PublishedPost {
        let now = SystemTime::now();
        PublishedPost {
            publication: Publication {
                id: PublicationId::new(),
                owner: ProfileId::new(),
                project: VideoProjectId::new(),
                account: NetworkAccountId::new(),
                network,
                render: RenderId::new(),
                link: Some(PostLink::restore(
                    network,
                    "abc".into(),
                    "https://example.com/abc".into(),
                )),
                kind: PublicationKind::Manual,
                posted_at: now,
                linked_at: now,
                checked_at: None,
                missing_since: None,
                insights_id: None,
            },
            history: Vec::new(),
            retention: None,
            access: None,
        }
    }

    fn snapshot(post: &PublishedPost) -> MetricsSnapshot {
        MetricsSnapshot {
            publication: post.publication.id,
            taken_at: SystemTime::now(),
            views: 100,
            likes: Some(7),
            comments: Some(2),
            owner: None,
            insights: Insights::default(),
        }
    }

    fn owner(earnings: Earnings) -> OwnerMetrics {
        OwnerMetrics {
            views: 100,
            engaged_views: 60,
            minutes_watched: 40,
            average_view_seconds: 24,
            average_view_share: Share::from_ten_thousandths(4_000),
            earnings,
        }
    }

    fn curve(post: &PublishedPost, points: usize) -> PostRetention {
        let points = (0..points)
            .map(|i| RetentionPoint {
                elapsed: Share::from_ten_thousandths(i as u32 * 100),
                watch: Share::from_ten_thousandths(9_000 - i as u32 * 100),
                relative: None,
            })
            .collect();
        PostRetention {
            publication: post.publication.id,
            read_at: SystemTime::now(),
            curve: RetentionCurve::of(points),
        }
    }

    #[test]
    fn a_post_with_no_numbers_has_nothing_to_explain() {
        let post = linked(Network::YouTube);
        assert!(MetricsHelp::of(&post, false).is_empty());
        // X keeps the link only: a snapshot would not be drawn.
        let mut x = linked(Network::X);
        x.history.push(snapshot(&x));
        assert!(MetricsHelp::of(&x, false).is_empty());
    }

    #[test]
    fn public_numbers_explain_only_what_the_owner_hides() {
        let mut post = linked(Network::YouTube);
        post.history.push(snapshot(&post));
        assert!(MetricsHelp::of(&post, false).is_empty());
        post.history[0].likes = None;
        assert_eq!(MetricsHelp::of(&post, false), [MetricsHelp::Hidden]);
        post.history[0].comments = None;
        assert_eq!(MetricsHelp::of(&post, false), [MetricsHelp::Hidden]);
    }

    #[test]
    fn the_owners_numbers_explain_engaged_views_and_the_money() {
        let mut post = linked(Network::YouTube);
        let mut first = snapshot(&post);
        first.owner = Some(owner(Earnings::Monetized(MoneyReport {
            revenue: Money::from_cents(120),
            cpm: Money::from_cents(400),
            playback_cpm: Money::from_cents(300),
        })));
        post.history.push(first);
        assert_eq!(
            MetricsHelp::of(&post, false),
            [
                MetricsHelp::EngagedViews,
                MetricsHelp::Rpm,
                MetricsHelp::Cpm,
                MetricsHelp::PlaybackCpm
            ]
        );
        // The latest snapshot may lack the owner's numbers: the one
        // before still shows them.
        post.history.push(snapshot(&post));
        assert_eq!(MetricsHelp::of(&post, false)[0], MetricsHelp::EngagedViews);
        post.history[0].owner = Some(owner(Earnings::NotMonetized));
        assert_eq!(
            MetricsHelp::of(&post, false),
            [MetricsHelp::EngagedViews, MetricsHelp::NotMonetized]
        );
    }

    #[test]
    fn a_reel_explains_its_own_figures_and_what_instagram_left_out() {
        let mut reel = linked(Network::InstagramReels);
        let mut first = snapshot(&reel);
        first.insights = Insights {
            shares: Some(1),
            saves: Some(2),
            reach: Some(50),
            interactions: Some(9),
            average_watch: Some(std::time::Duration::from_secs(8)),
            watch_time: Some(std::time::Duration::from_secs(800)),
        };
        reel.history.push(first);
        assert_eq!(
            MetricsHelp::of(&reel, false),
            [MetricsHelp::Reach, MetricsHelp::Interactions]
        );
        // A number left out is said once, where it first shows.
        reel.history[0].insights.shares = None;
        reel.history[0].insights.watch_time = None;
        assert_eq!(
            MetricsHelp::of(&reel, false),
            [
                MetricsHelp::NotReported(Network::InstagramReels),
                MetricsHelp::Reach,
                MetricsHelp::Interactions
            ]
        );
        reel.history[0].insights.shares = Some(1);
        assert_eq!(
            MetricsHelp::of(&reel, false),
            [
                MetricsHelp::Reach,
                MetricsHelp::Interactions,
                MetricsHelp::NotReported(Network::InstagramReels)
            ]
        );
    }

    #[test]
    fn a_tiktok_post_explains_only_a_number_left_out() {
        let mut post = linked(Network::TikTok);
        let mut first = snapshot(&post);
        first.insights.shares = Some(3);
        post.history.push(first);
        assert!(MetricsHelp::of(&post, false).is_empty());
        post.history[0].likes = None;
        assert_eq!(
            MetricsHelp::of(&post, false),
            [MetricsHelp::NotReported(Network::TikTok)]
        );
    }

    #[test]
    fn the_curve_and_its_drops_are_explained_while_they_show() {
        let mut post = linked(Network::YouTube);
        post.history.push(snapshot(&post));
        post.retention = Some(curve(&post, 0));
        assert!(MetricsHelp::of(&post, false).is_empty());
        post.retention = Some(curve(&post, 5));
        assert_eq!(MetricsHelp::of(&post, false), [MetricsHelp::Retention]);
        assert_eq!(
            MetricsHelp::of(&post, true),
            [MetricsHelp::Retention, MetricsHelp::Drops]
        );
    }

    /// `post` as an upload of Bardo's in `status`, asked to be `visibility`.
    fn uploaded(
        mut post: PublishedPost,
        status: UploadStatus,
        visibility: Visibility,
    ) -> PublishedPost {
        post.publication.kind = PublicationKind::Uploaded(Upload {
            status,
            visibility,
            publish_at: None,
            job: JobId::new(),
            issue: None,
            network_id: None,
            claimed_at: None,
            thumbnail: None,
        });
        post
    }

    #[test]
    fn an_upload_whose_numbers_do_not_show_explains_nothing() {
        // A YouTube upload nobody can open by its id shows its state
        // alone, whatever a sync read before.
        for (status, visibility) in [
            (UploadStatus::Published, Visibility::Private),
            (UploadStatus::Processing, Visibility::Public),
        ] {
            let mut post = uploaded(linked(Network::YouTube), status, visibility);
            let mut first = snapshot(&post);
            first.likes = None;
            first.owner = Some(owner(Earnings::NotMonetized));
            post.history.push(first);
            post.retention = Some(curve(&post, 5));
            assert!(MetricsHelp::of(&post, false).is_empty());
        }
        // A Reel still processing and a TikTok draft are no posts yet.
        for network in [Network::InstagramReels, Network::TikTok] {
            let mut post = uploaded(
                linked(network),
                UploadStatus::Processing,
                Visibility::Public,
            );
            let mut first = snapshot(&post);
            first.likes = None;
            post.history.push(first);
            assert!(MetricsHelp::of(&post, false).is_empty());
        }
    }

    #[test]
    fn a_curve_is_explained_on_youtube_only() {
        for network in [Network::InstagramReels, Network::TikTok] {
            let mut post = linked(network);
            let mut first = snapshot(&post);
            first.insights.shares = Some(1);
            post.history.push(first);
            post.retention = Some(curve(&post, 5));
            assert!(!MetricsHelp::of(&post, false).contains(&MetricsHelp::Retention));
        }
    }

    #[test]
    fn performance_explains_itself_then_the_sync_then_the_post_on_screen() {
        assert_eq!(
            PerformanceHelp::of(false, false, None),
            [PerformanceHelp::About]
        );
        assert_eq!(
            PerformanceHelp::of(true, false, None),
            [PerformanceHelp::About, PerformanceHelp::Sync]
        );
        assert_eq!(
            PerformanceHelp::of(true, true, None),
            [
                PerformanceHelp::About,
                PerformanceHelp::Sync,
                PerformanceHelp::Chart
            ]
        );
        let mut post = linked(Network::YouTube);
        post.history.push(snapshot(&post));
        post.history[0].likes = None;
        assert_eq!(
            PerformanceHelp::of(true, false, Some((&post, true))),
            [
                PerformanceHelp::About,
                PerformanceHelp::Sync,
                PerformanceHelp::Figure(MetricsHelp::Hidden),
                PerformanceHelp::Figure(MetricsHelp::Drops)
            ]
        );
        // With no channel on screen there is no post to explain.
        assert_eq!(
            PerformanceHelp::of(false, true, Some((&post, true))),
            [PerformanceHelp::About]
        );
    }

    #[test]
    fn the_dossier_explains_only_the_tab_on_screen() {
        let nothing = DossierShown::default();
        assert_eq!(
            DossierHelp::of(DossierPage::Unavailable, nothing),
            [DossierHelp::About]
        );
        assert_eq!(
            DossierHelp::of(DossierPage::Start, nothing),
            [DossierHelp::About, DossierHelp::Start]
        );
        assert_eq!(
            DossierHelp::of(DossierPage::Research, nothing),
            [DossierHelp::Optional, DossierHelp::Marks, DossierHelp::Runs]
        );
        assert_eq!(
            DossierHelp::of(DossierPage::Entries, nothing),
            [DossierHelp::Optional, DossierHelp::Entries]
        );
        assert_eq!(
            DossierHelp::of(DossierPage::Media, nothing),
            [
                DossierHelp::Optional,
                DossierHelp::PoolTerms,
                DossierHelp::Pool,
                DossierHelp::Declared,
                DossierHelp::OwnFootage,
                DossierHelp::CreditsOnScreen
            ]
        );
    }

    #[test]
    fn a_part_of_the_dossier_is_explained_while_it_shows() {
        let everything = DossierShown {
            finish: Some(Finish::Documentary),
            questions: true,
            confirm_all: true,
            save_to_world: true,
        };
        assert_eq!(
            DossierHelp::of(DossierPage::Research, everything),
            [
                DossierHelp::Optional,
                DossierHelp::Marks,
                DossierHelp::Finish(Finish::Documentary),
                DossierHelp::Questions,
                DossierHelp::Runs
            ]
        );
        assert_eq!(
            DossierHelp::of(DossierPage::Entries, everything),
            [
                DossierHelp::Optional,
                DossierHelp::Entries,
                DossierHelp::ConfirmAll,
                DossierHelp::SaveToWorld
            ]
        );
        // What another tab shows is not said on this one.
        assert!(!DossierHelp::of(DossierPage::Media, everything).contains(&DossierHelp::Questions));
        assert!(
            !DossierHelp::of(DossierPage::Start, everything).contains(&DossierHelp::ConfirmAll)
        );
    }

    #[test]
    fn a_sentence_names_the_figure_it_explains() {
        let app = app();
        assert_eq!(
            app.metrics_help(MetricsHelp::Cpm),
            "CPM: Gross revenue per 1,000 ad impressions."
        );
        assert_eq!(
            app.metrics_help(MetricsHelp::NotReported(Network::InstagramReels)),
            "—: Instagram Reels didn't report this number for the post. That's not the same as zero."
        );
        // The drops' sentence names its own subject.
        assert!(
            app.metrics_help(MetricsHelp::Drops)
                .starts_with("The steepest drops")
        );
        assert_eq!(
            app.dossier_help(DossierHelp::Finish(Finish::Documentary)),
            format!(
                "{}: {}",
                app.text(Text::FinishName(Finish::Documentary)),
                app.text(Text::FinishHint(Finish::Documentary))
            )
        );
        assert_eq!(
            app.dossier_help(DossierHelp::Marks),
            app.text(Text::DossierMarksHint)
        );
    }

    #[test]
    fn every_sentence_of_the_dossier_is_a_whole_sentence() {
        let app = app();
        for help in [
            DossierHelp::About,
            DossierHelp::Optional,
            DossierHelp::Start,
            DossierHelp::Marks,
            DossierHelp::Questions,
            DossierHelp::Runs,
            DossierHelp::Entries,
            DossierHelp::ConfirmAll,
            DossierHelp::SaveToWorld,
            DossierHelp::Pool,
            DossierHelp::PoolTerms,
            DossierHelp::Declared,
            DossierHelp::OwnFootage,
            DossierHelp::CreditsOnScreen,
        ] {
            // A sentence, not a title: the runs' mark held its title only.
            assert!(app.dossier_help(help).ends_with('.'), "{help:?}");
        }
    }
}
