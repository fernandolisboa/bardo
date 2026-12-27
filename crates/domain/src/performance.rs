//! Past performance (CONTEXT.md, PRD story 82): how the channel's own
//! published videos did, as the theme ranking reads it.
//!
//! Videos are compared on their first week: the views each publication had
//! seven days after it went live, read off its metrics snapshots. Between
//! two snapshots views are taken to grow in a straight line; where the
//! snapshots do not reach across day seven, views are taken to grow like
//! the square root of age (fast at first, then slower), which is how the
//! figure is projected from a publication's first days or read back from a
//! first sync in its second week. A publication first synced later than
//! that says nothing about its first week and is left out; one synced only
//! before its second day says too little yet.
//!
//! The decision engine reads each video as where it stands against the
//! channel's usual (its median first week), with the views beside it, and
//! relates the idea it scores to the videos it resembles.

use std::collections::HashMap;
use std::time::{Duration, SystemTime};

use crate::{
    MetricsSnapshot, Niche, Publication, PublicationId, Reason, VideoProject, VideoProjectId,
};

/// The age at which videos are compared.
pub const FIRST_WEEK: Duration = Duration::from_secs(7 * 24 * 3600);
/// The youngest a snapshot may be for a first week to be projected from it.
pub const FIRST_WEEK_MIN_AGE: Duration = Duration::from_secs(2 * 24 * 3600);
/// The oldest a publication's first snapshot past a week may be for its
/// first week to be read back from it.
pub const FIRST_WEEK_LATEST_SYNC: Duration = Duration::from_secs(14 * 24 * 3600);

/// A video's views at seven days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FirstWeek {
    pub views: u64,
    /// Projected from snapshots of its first days only.
    pub projected: bool,
}

/// One publication's views at seven days, from its snapshots (any order).
/// Read between the snapshots around day seven; from zero along a square
/// root curve when the first snapshot comes in the second week; projected
/// along that curve from the newest snapshot of the first week (at least
/// [`FIRST_WEEK_MIN_AGE`] old) otherwise. `None` when no snapshot can say.
pub fn first_week(posted_at: SystemTime, snapshots: &[MetricsSnapshot]) -> Option<FirstWeek> {
    let mut points: Vec<(f64, f64)> = snapshots
        .iter()
        .filter_map(|snapshot| {
            let age = snapshot.taken_at.duration_since(posted_at).ok()?;
            (!age.is_zero()).then_some((age.as_secs_f64(), snapshot.views as f64))
        })
        .collect();
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    let week = FIRST_WEEK.as_secs_f64();
    // Views at `week` on the curve through zero and (age, views).
    let along_curve = |(age, views): (f64, f64)| views * (week / age).sqrt();
    let after = points
        .iter()
        .position(|&(age, _)| age >= week)
        .filter(|&ix| points[ix].0 <= FIRST_WEEK_LATEST_SYNC.as_secs_f64());
    let (views, projected) = match after {
        Some(0) => (along_curve(points[0]), false),
        Some(ix) => {
            let (age_after, views_after) = points[ix];
            let (age_before, views_before) = points[ix - 1];
            let share = (week - age_before) / (age_after - age_before);
            (views_before + (views_after - views_before) * share, false)
        }
        None => {
            let &newest = points.iter().rev().find(|&&(age, _)| age < week)?;
            if newest.0 < FIRST_WEEK_MIN_AGE.as_secs_f64() {
                return None;
            }
            (along_curve(newest), true)
        }
    };
    Some(FirstWeek {
        views: views.max(0.0).round() as u64,
        projected,
    })
}

/// One published video project of the channel and its first week: its
/// publications with one, added up (only YouTube has public numbers today).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishedVideo {
    pub project: VideoProjectId,
    pub title: String,
    pub niche: Niche,
    /// When the earliest of its publications with a first week went live.
    pub posted_at: SystemTime,
    pub first_week: FirstWeek,
}

/// Where a video stands against the channel's usual first week (its
/// median).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Standing {
    FarBelow,
    Below,
    Usual,
    Above,
    FarAbove,
}

impl Standing {
    /// Bands of the ratio to the usual: under half, under 0.8, up to 1.25,
    /// up to double, beyond.
    pub fn of(views: u64, usual: u64) -> Self {
        if usual == 0 {
            return if views == 0 {
                Standing::Usual
            } else {
                Standing::FarAbove
            };
        }
        let ratio = views as f64 / usual as f64;
        match ratio {
            r if r < 0.5 => Standing::FarBelow,
            r if r < 0.8 => Standing::Below,
            r if r <= 1.25 => Standing::Usual,
            r if r <= 2.0 => Standing::Above,
            _ => Standing::FarAbove,
        }
    }
}

/// What the figure in a past performance reason averages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EvidenceScope {
    /// The channel's videos in the theme's niche.
    Niche,
    /// Every video of the channel, when none is in the niche yet.
    Channel,
}

impl EvidenceScope {
    /// Stable name stored in the database.
    pub fn code(self) -> &'static str {
        match self {
            EvidenceScope::Niche => "niche",
            EvidenceScope::Channel => "channel",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        [EvidenceScope::Niche, EvidenceScope::Channel]
            .into_iter()
            .find(|scope| scope.code() == code)
    }
}

/// The numbers behind a past performance reason, for the user to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerformanceEvidence {
    pub scope: EvidenceScope,
    /// The average first week of the videos in scope.
    pub average_views: u64,
    /// Videos in scope.
    pub videos: u32,
    /// Of those, projected from their first days.
    pub projected: u32,
    /// Every video of the channel the engine read; how much the reason
    /// weighs grows with it.
    pub basis: u32,
}

/// The fourth reason of a ranking, when the channel has history: the
/// engine's 0–100 score of how the idea would do next to the channel's
/// own videos, with the numbers it saw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PerformanceReason {
    pub reason: Reason,
    pub evidence: PerformanceEvidence,
}

/// A channel's published videos with a first week, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PastPerformance {
    videos: Vec<PublishedVideo>,
}

impl PastPerformance {
    /// The first weeks of the channel's video projects: `publications` and
    /// `snapshots` of the channel, matched to `projects`. Publications of
    /// other projects are left out, as are projects without a first week
    /// yet. Ad projects are left out too: an ad is made for a product, and
    /// how it did says nothing of how the channel's own ideas do. So are
    /// highlights: they are what somebody said in a source (#709).
    pub fn of_channel(
        projects: &[VideoProject],
        publications: &[Publication],
        snapshots: &[MetricsSnapshot],
    ) -> Self {
        let mut histories: HashMap<PublicationId, Vec<MetricsSnapshot>> = HashMap::new();
        for snapshot in snapshots {
            histories
                .entry(snapshot.publication)
                .or_default()
                .push(*snapshot);
        }
        let mut videos: Vec<PublishedVideo> = projects
            .iter()
            .filter(|project| !project.is_ad() && !project.is_highlight())
            .filter_map(|project| {
                let mut views = 0u64;
                let mut projected = false;
                let mut posted_at: Option<SystemTime> = None;
                for publication in publications.iter().filter(|p| p.project == project.id) {
                    let history = histories
                        .get(&publication.id)
                        .map_or(&[][..], Vec::as_slice);
                    let Some(week) = first_week(publication.posted_at, history) else {
                        continue;
                    };
                    views = views.saturating_add(week.views);
                    projected |= week.projected;
                    posted_at = Some(posted_at.map_or(publication.posted_at, |earliest| {
                        earliest.min(publication.posted_at)
                    }));
                }
                Some(PublishedVideo {
                    project: project.id,
                    title: project.title.clone(),
                    niche: project.niche.clone(),
                    posted_at: posted_at?,
                    first_week: FirstWeek { views, projected },
                })
            })
            .collect();
        videos.sort_by_key(|video| std::cmp::Reverse(video.posted_at));
        Self { videos }
    }

    /// Newest first.
    pub fn videos(&self) -> &[PublishedVideo] {
        &self.videos
    }

    pub fn is_empty(&self) -> bool {
        self.videos.is_empty()
    }

    /// The channel's usual first week: the median, so one viral video does
    /// not make every other one look weak. The lower middle on an even
    /// count.
    pub fn usual(&self) -> Option<u64> {
        let mut views: Vec<u64> = self.videos.iter().map(|v| v.first_week.views).collect();
        views.sort_unstable();
        views.get(views.len().checked_sub(1)? / 2).copied()
    }

    /// The numbers a reason for an idea in `niche` shows: the niche's
    /// videos, or every video when the niche has none. `None` without
    /// history.
    pub fn evidence(&self, niche: &Niche) -> Option<PerformanceEvidence> {
        let in_niche: Vec<&PublishedVideo> = self
            .videos
            .iter()
            .filter(|video| video.niche.key() == niche.key())
            .collect();
        let (scope, videos) = if in_niche.is_empty() {
            (EvidenceScope::Channel, self.videos.iter().collect())
        } else {
            (EvidenceScope::Niche, in_niche)
        };
        let count = videos.len() as u64;
        if count == 0 {
            return None;
        }
        let total: u128 = videos.iter().map(|v| u128::from(v.first_week.views)).sum();
        let average = (total + u128::from(count) / 2) / u128::from(count);
        Some(PerformanceEvidence {
            scope,
            average_views: u64::try_from(average).unwrap_or(u64::MAX),
            videos: count as u32,
            projected: videos.iter().filter(|v| v.first_week.projected).count() as u32,
            basis: self.videos.len() as u32,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ChannelId, Network, NetworkAccountId, PostLink, ProfileId, RenderId, ThemeId};

    const DAY: u64 = 24 * 3600;

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000 + secs)
    }

    fn snap(publication: PublicationId, day: f64, views: u64) -> MetricsSnapshot {
        MetricsSnapshot {
            publication,
            taken_at: at((day * DAY as f64) as u64),
            views,
            likes: None,
            comments: None,
            owner: None,
            insights: crate::Insights::default(),
        }
    }

    fn week(posted: SystemTime, snaps: &[MetricsSnapshot]) -> Option<(u64, bool)> {
        first_week(posted, snaps).map(|w| (w.views, w.projected))
    }

    #[test]
    fn a_week_is_read_between_the_snapshots_around_it() {
        let p = PublicationId::new();
        // 1,000 at day 5, 3,000 at day 9: day 7 sits halfway.
        let snaps = [snap(p, 9.0, 3_000), snap(p, 5.0, 1_000)];
        assert_eq!(week(at(0), &snaps), Some((2_000, false)));
        // Exactly at seven days.
        assert_eq!(week(at(0), &[snap(p, 7.0, 4_200)]), Some((4_200, false)));
    }

    #[test]
    fn the_first_week_reads_public_views_even_with_owner_numbers() {
        let p = PublicationId::new();
        let owned = |snapshot: MetricsSnapshot| MetricsSnapshot {
            owner: Some(crate::OwnerMetrics {
                views: 1,
                engaged_views: 1,
                minutes_watched: 1,
                average_view_seconds: 1,
                average_view_share: crate::Share::default(),
                earnings: crate::Earnings::NotMonetized,
            }),
            ..snapshot
        };
        let week = first_week(
            at(0),
            &[owned(snap(p, 5.0, 1_000)), owned(snap(p, 9.0, 3_000))],
        )
        .unwrap();
        assert_eq!(week.views, 2_000, "engaged views arrive days late");
    }

    #[test]
    fn a_first_snapshot_in_the_second_week_is_read_back_along_the_curve() {
        let p = PublicationId::new();
        // 14,000 at day 14: 14,000 · √(7/14).
        assert_eq!(
            week(at(0), &[snap(p, 14.0, 14_000), snap(p, 60.0, 90_000)]),
            Some((9_899, false))
        );
    }

    #[test]
    fn a_first_sync_after_two_weeks_says_nothing_about_the_first_week() {
        let p = PublicationId::new();
        // A back-catalog video linked a year after it went live.
        assert_eq!(week(at(0), &[snap(p, 365.0, 100_000)]), None);
        // Unless an early snapshot exists: then it is projected from that.
        assert_eq!(
            week(at(0), &[snap(p, 3.5, 1_000), snap(p, 30.0, 9_000)]),
            Some((1_414, true))
        );
        // Snapshots on both sides of day seven still bracket it.
        assert_eq!(
            week(at(0), &[snap(p, 6.0, 600), snap(p, 8.0, 800)]),
            Some((700, false))
        );
    }

    #[test]
    fn early_snapshots_project_the_week_and_very_early_ones_wait() {
        let p = PublicationId::new();
        // 1,000 at day 3.5: 1,000 · √2.
        assert_eq!(week(at(0), &[snap(p, 3.5, 1_000)]), Some((1_414, true)));
        assert_eq!(
            week(at(0), &[snap(p, 2.0, 500), snap(p, 3.5, 1_000)]),
            Some((1_414, true)),
            "the newest of the first week"
        );
        assert_eq!(
            week(at(0), &[snap(p, 1.0, 900), snap(p, 1.9, 1_000)]),
            None,
            "under two days says too little"
        );
        assert_eq!(week(at(0), &[]), None);
    }

    #[test]
    fn snapshots_before_the_post_went_live_are_ignored() {
        let p = PublicationId::new();
        let posted = at(10 * DAY);
        let snaps = [snap(p, 9.0, 50), snap(p, 10.0, 60), snap(p, 17.0, 700)];
        assert_eq!(week(posted, &snaps), Some((700, false)));
    }

    #[test]
    fn a_recount_never_reads_below_zero() {
        let p = PublicationId::new();
        let snaps = [snap(p, 6.0, 100), snap(p, 8.0, 0)];
        assert_eq!(week(at(0), &snaps), Some((50, false)));
    }

    #[test]
    fn standing_bands_follow_the_ratio_to_the_usual() {
        assert_eq!(Standing::of(400, 1_000), Standing::FarBelow);
        assert_eq!(Standing::of(500, 1_000), Standing::Below);
        assert_eq!(Standing::of(800, 1_000), Standing::Usual);
        assert_eq!(Standing::of(1_250, 1_000), Standing::Usual);
        assert_eq!(Standing::of(2_000, 1_000), Standing::Above);
        assert_eq!(Standing::of(2_001, 1_000), Standing::FarAbove);
        assert_eq!(Standing::of(0, 0), Standing::Usual);
        assert_eq!(Standing::of(5, 0), Standing::FarAbove);
    }

    #[test]
    fn scope_codes_round_trip() {
        for scope in [EvidenceScope::Niche, EvidenceScope::Channel] {
            assert_eq!(EvidenceScope::from_code(scope.code()), Some(scope));
        }
        assert_eq!(EvidenceScope::from_code("theme"), None);
    }

    struct Channel {
        owner: ProfileId,
        channel: ChannelId,
        projects: Vec<VideoProject>,
        publications: Vec<Publication>,
        snapshots: Vec<MetricsSnapshot>,
    }

    impl Channel {
        fn new() -> Self {
            Self {
                owner: ProfileId::new(),
                channel: ChannelId::new(),
                projects: Vec::new(),
                publications: Vec::new(),
                snapshots: Vec::new(),
            }
        }

        fn project(&mut self, title: &str, niche: &str) -> VideoProjectId {
            let project = VideoProject {
                id: VideoProjectId::new(),
                owner: self.owner,
                channel: Some(self.channel),
                niche: Niche::new(niche).unwrap(),
                theme: Some(ThemeId::new()),
                title: title.into(),
                created_at: at(0),
                persona: None,
                format: None,
                production: None,
                hook_model: crate::HookModel::default(),
                opening_text: true,
                spend_cap: crate::SpendCap::Default,
                style: None,
                length: None,
                product: None,
                highlight: false,
            };
            let id = project.id;
            self.projects.push(project);
            id
        }

        /// A post of `project` on `network`, live on `day`, with `views`
        /// on each (day, views).
        fn post(
            &mut self,
            project: VideoProjectId,
            network: Network,
            day: u64,
            views: &[(f64, u64)],
        ) {
            let url = match network {
                Network::YouTube => format!(
                    "https://www.youtube.com/watch?v=vid{:08}",
                    self.publications.len()
                ),
                _ => format!(
                    "https://www.tiktok.com/@a/video/7{:018}",
                    self.publications.len()
                ),
            };
            let publication = Publication {
                id: PublicationId::new(),
                owner: self.owner,
                project,
                account: NetworkAccountId::new(),
                render: RenderId::new(),
                network,
                link: Some(PostLink::parse(network, &url).unwrap()),
                kind: crate::PublicationKind::Manual,
                posted_at: at(day * DAY),
                linked_at: at(day * DAY),
                checked_at: None,
                missing_since: None,
                insights_id: None,
            };
            for &(age, n) in views {
                self.snapshots
                    .push(snap(publication.id, day as f64 + age, n));
            }
            self.publications.push(publication);
        }

        fn past(&self) -> PastPerformance {
            PastPerformance::of_channel(&self.projects, &self.publications, &self.snapshots)
        }
    }

    #[test]
    fn videos_are_projects_with_a_first_week_newest_first() {
        let mut c = Channel::new();
        let old = c.project("Old", "space history");
        c.post(old, Network::YouTube, 0, &[(7.0, 1_000)]);
        let new = c.project("New", "space history");
        c.post(new, Network::YouTube, 20, &[(3.5, 500)]);
        let fresh = c.project("Too fresh", "space history");
        c.post(fresh, Network::YouTube, 30, &[(1.0, 100)]);
        c.project("Not posted", "space history");
        let tiktok_only = c.project("TikTok only", "space history");
        c.post(tiktok_only, Network::TikTok, 0, &[]);

        let past = c.past();
        let titles: Vec<_> = past.videos().iter().map(|v| v.title.as_str()).collect();
        assert_eq!(titles, ["New", "Old"]);
        assert_eq!(
            past.videos()[0].first_week,
            FirstWeek {
                views: 707,
                projected: true
            }
        );
        assert_eq!(past.videos()[0].niche.label(), "space history");
        assert_eq!(past.videos()[1].posted_at, at(0));
    }

    #[test]
    fn a_projects_posts_add_up() {
        let mut c = Channel::new();
        let project = c.project("Twice", "space history");
        c.post(project, Network::YouTube, 2, &[(7.0, 1_000)]);
        c.post(project, Network::TikTok, 1, &[(7.0, 300)]);
        let past = c.past();
        assert_eq!(past.videos().len(), 1);
        assert_eq!(past.videos()[0].first_week.views, 1_300);
        assert_eq!(past.videos()[0].posted_at, at(DAY), "the first post");
    }

    #[test]
    fn posts_of_other_channels_projects_are_left_out() {
        let mut c = Channel::new();
        let mine = c.project("Mine", "space history");
        c.post(mine, Network::YouTube, 0, &[(7.0, 1_000)]);
        c.post(VideoProjectId::new(), Network::YouTube, 0, &[(7.0, 9_000)]);
        assert_eq!(c.past().videos().len(), 1);
    }

    #[test]
    fn ad_projects_are_left_out() {
        let mut c = Channel::new();
        let mine = c.project("Mine", "space history");
        c.post(mine, Network::YouTube, 0, &[(7.0, 1_000)]);
        let ad = c.project("An ad", "desk lamps");
        c.post(ad, Network::YouTube, 0, &[(7.0, 90_000)]);
        c.projects[1].product = Some(crate::ProductId::new());

        let past = c.past();
        let titles: Vec<_> = past.videos().iter().map(|v| v.title.as_str()).collect();
        assert_eq!(titles, ["Mine"]);
        assert_eq!(past.usual(), Some(1_000));
    }

    #[test]
    fn the_usual_is_the_median_first_week() {
        let mut c = Channel::new();
        assert_eq!(c.past().usual(), None);
        for (title, views) in [("a", 100), ("b", 1_000), ("c", 50_000)] {
            let p = c.project(title, "space history");
            c.post(p, Network::YouTube, 0, &[(7.0, views)]);
        }
        let past = c.past();
        assert_eq!(
            past.usual(),
            Some(1_000),
            "one viral video does not move it"
        );
        let standings: Vec<_> = past
            .videos()
            .iter()
            .map(|v| (v.title.as_str(), Standing::of(v.first_week.views, 1_000)))
            .collect();
        assert!(standings.contains(&("a", Standing::FarBelow)));
        assert!(standings.contains(&("b", Standing::Usual)));
        assert!(standings.contains(&("c", Standing::FarAbove)));

        let d = c.project("d", "space history");
        c.post(d, Network::YouTube, 0, &[(7.0, 2_000)]);
        assert_eq!(c.past().usual(), Some(1_000), "the lower middle");
    }

    #[test]
    fn evidence_averages_the_niche_or_else_the_channel() {
        let mut c = Channel::new();
        assert_eq!(
            c.past().evidence(&Niche::new("space history").unwrap()),
            None
        );
        for (title, niche, views, age) in [
            ("a", "space history", 1_000, 7.0),
            ("b", "Space  History", 2_000, 3.5),
            ("c", "deep sea", 9_000, 7.0),
        ] {
            let p = c.project(title, niche);
            c.post(p, Network::YouTube, 0, &[(age, views)]);
        }
        let past = c.past();
        assert_eq!(
            past.evidence(&Niche::new("space history").unwrap()),
            Some(PerformanceEvidence {
                scope: EvidenceScope::Niche,
                // (1,000 + 2,000 · √2) / 2
                average_views: 1_914,
                videos: 2,
                projected: 1,
                basis: 3,
            })
        );
        assert_eq!(
            past.evidence(&Niche::new("volcanoes").unwrap()),
            Some(PerformanceEvidence {
                scope: EvidenceScope::Channel,
                average_views: 4_276,
                videos: 3,
                projected: 1,
                basis: 3,
            })
        );
    }
}
