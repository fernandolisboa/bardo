//! Performance screen (#29): a channel's linked posts and how they
//! perform. The figures add up the latest public numbers of its YouTube
//! posts, led by engaged views, watch time and revenue when the channel's
//! account is connected (#79), and of its Instagram and TikTok posts when
//! their account is connected (#85); under them the chart follows the
//! channel's views over the syncs (#872). Its posts line up by date or by
//! views, and the picked post shows its own numbers, retention and history
//! after the channel's (#974). Syncing runs
//! as a job in `bardo_app`; this view polls the job revision and re-reads
//! when it moves.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use bardo_app::bardo_domain::{Channel, ChannelId, Job, PublicationId, VideoProjectId};
use bardo_app::{
    Bardo, CHART_FROM, ChannelMetricsView, ChannelPost, CutRetention, Destination, GuidePlace,
    OwnerAccess, PerformanceHelp, Pictured, PostOrder, Text, ViewsChart, ViewsReading,
};
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::{StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, Entity, EventEmitter, FocusHandle, ScrollHandle,
    SharedString, Subscription, Task, Window, div,
};

use crate::appearance::look;
use crate::empties;
use crate::icons;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::metrics;
use crate::miniatures::MiniatureLoader;
use crate::parts::{
    Collection, CollectionKind, EmptyState, Figure, Header, Inspector, Measure, Notice, PageRoom,
    ScreenParts, Tile,
};
use crate::shell::tr;
use crate::views_chart::{self, ViewsPlot};
use crate::{guide, layout};

/// How often the screen checks the job queue for changes.
const POLL_EVERY: Duration = Duration::from_millis(100);

/// A channel in the picker.
#[derive(Clone)]
struct ChannelChoice {
    id: ChannelId,
    title: SharedString,
}

impl SearchableListItem for ChannelChoice {
    type Value = ChannelId;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        kit::option_name(self.title())
    }

    fn value(&self) -> &ChannelId {
        &self.id
    }
}

type ChannelSelect = Entity<SelectState<SearchableVec<ChannelChoice>>>;

/// Opens a project's editor with its YouTube video's retention over the
/// cut, at a drop's start when given.
pub struct OpenRetention {
    pub project: VideoProjectId,
    pub at: Option<Duration>,
}

pub struct PerformanceScreen {
    /// The list's focus: the arrows open another record.
    list_keys: FocusHandle,
    bardo: Entity<Bardo>,
    channels: Vec<Channel>,
    channel_select: ChannelSelect,
    selected: Option<ChannelId>,
    view: Option<ChannelMetricsView>,
    /// How the list orders the posts.
    order: PostOrder,
    /// The post open beside the list.
    picked: Option<PublicationId>,
    /// The picture that stands for each post's video, read once while the
    /// channel is on screen: a sync reads the numbers again at each step.
    pictures: HashMap<VideoProjectId, Option<Pictured>>,
    /// Their miniatures, made in the background (#400).
    miniatures: MiniatureLoader,
    error: Option<Text>,
    revision: u64,
    /// The metrics sync as last read: the numbers change only with it.
    sync_job: Option<Job>,
    /// The post's scroll, so the tour can bring its drops into view.
    record_scroll: ScrollHandle,
    /// A post was just picked: it comes into view under the channel's
    /// figures and chart.
    reveal_post: Rc<Cell<bool>>,
    /// The shown post's curve over its project's cut, worked out when the
    /// post shown or its numbers change.
    over: Option<(PublicationId, Option<CutRetention>)>,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl PerformanceScreen {
    /// The channel whose posts are shown.
    pub fn channel(&self) -> Option<ChannelId> {
        self.selected
    }

    pub fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let channel_select =
            cx.new(|cx| SelectState::new(SearchableVec::new(Vec::new()), None, window, cx));
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                if this.update(cx, |this, cx| this.poll(cx)).is_err() {
                    break;
                }
            }
        });
        let subscriptions = vec![cx.subscribe_in(
            &channel_select,
            window,
            |this, _, event: &SelectEvent<SearchableVec<ChannelChoice>>, _, cx| {
                let SelectEvent::Confirm(Some(id)) = event else {
                    return;
                };
                if this.selected != Some(*id) {
                    this.select(*id, cx);
                }
            },
        )];
        let revision = bardo.read(cx).jobs_revision();
        let mut screen = Self {
            list_keys: crate::parts::list_focus(cx),
            bardo,
            channels: Vec::new(),
            channel_select,
            selected: None,
            view: None,
            order: PostOrder::default(),
            picked: None,
            pictures: HashMap::new(),
            miniatures: MiniatureLoader::default(),
            error: None,
            revision,
            sync_job: None,
            record_scroll: ScrollHandle::new(),
            reveal_post: Rc::default(),
            over: None,
            _poll: poll,
            _subscriptions: subscriptions,
        };
        screen.reload(window, cx);
        screen
    }

    /// Re-reads the channels and the shown one's posts (posts are linked
    /// at a project's Publish stage), keeping the selection when it still
    /// exists.
    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        self.pictures.clear();
        self.channels = self.bardo.read(cx).channels().unwrap_or_default();
        let choices = SearchableVec::new(
            self.channels
                .iter()
                .map(|channel| ChannelChoice {
                    id: channel.id,
                    title: SharedString::from(channel.details.name().to_owned()),
                })
                .collect::<Vec<_>>(),
        );
        let target = self
            .selected
            .filter(|id| self.channels.iter().any(|c| c.id == *id))
            .or_else(|| self.channels.first().map(|c| c.id));
        self.channel_select.update(cx, |select, cx| {
            select.set_items(choices, window, cx);
            if let Some(id) = target {
                select.set_selected_value(&id, window, cx);
            }
        });
        self.selected = target;
        self.load(cx);
        cx.notify();
    }

    fn select(&mut self, id: ChannelId, cx: &mut Context<Self>) {
        self.selected = Some(id);
        self.picked = None;
        self.pictures.clear();
        self.error = None;
        self.load(cx);
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.over = None;
        let Some(id) = self.selected else {
            self.view = None;
            return;
        };
        match self.bardo.read(cx).channel_metrics(id) {
            Ok(view) => {
                let bardo = self.bardo.clone();
                let mut pictures = Vec::new();
                for post in &view.posts {
                    self.pictures.entry(post.project).or_insert_with(|| {
                        let picture = bardo.read(cx).video_picture(post.project);
                        pictures.extend(picture.clone());
                        picture
                    });
                }
                self.miniatures
                    .want(pictures, &bardo, |this: &mut Self| &mut this.miniatures, cx);
                self.view = Some(view);
            }
            Err(error) => {
                self.view = None;
                self.error = Some(error.message());
            }
        }
    }

    /// Numbers change while a sync runs; other jobs leave them alone.
    fn poll(&mut self, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let revision = bardo.jobs_revision();
        if revision == self.revision {
            return;
        }
        self.revision = revision;
        let job = bardo.latest_sync_job();
        if job != self.sync_job {
            self.sync_job = job;
            self.load(cx);
            cx.notify();
        }
    }

    /// Whether the channel has linked posts to show: the screen offers its
    /// tour only then.
    pub fn has_content(&self) -> bool {
        self.view
            .as_ref()
            .is_some_and(|view| !view.posts.is_empty())
    }

    fn sync_now(&mut self, cx: &mut Context<Self>) {
        self.error = self
            .bardo
            .read(cx)
            .sync_metrics()
            .err()
            .map(|error| error.message());
        self.load(cx);
        cx.notify();
    }

    fn pick(&mut self, id: PublicationId, cx: &mut Context<Self>) {
        self.picked = Some(id);
        self.reveal_post.set(true);
        cx.notify();
    }

    /// Orders the list; the post open beside it stays open.
    fn reorder(&mut self, order: PostOrder, cx: &mut Context<Self>) {
        self.picked = self
            .view
            .as_ref()
            .and_then(|view| self.shown(view))
            .map(|post| post.post.publication.id);
        self.order = order;
        cx.notify();
    }

    /// Works out the shown YouTube post's curve over its project's cut
    /// when another post shows.
    fn refresh_over(&mut self, cx: &mut Context<Self>) {
        let shown = self
            .view
            .as_ref()
            .and_then(|view| self.shown(view))
            .filter(|post| post.post.retention.is_some())
            .map(|post| (post.post.publication.id, post.post.publication.project));
        let Some((publication, project)) = shown else {
            self.over = None;
            return;
        };
        if self.over.as_ref().is_some_and(|(id, _)| *id == publication) {
            return;
        }
        let over = self
            .bardo
            .read(cx)
            .project_retention(project)
            .ok()
            .flatten()
            .filter(|over| over.publication == publication);
        self.over = Some((publication, over));
    }

    /// The post open beside the list: the picked one, else the list's
    /// first.
    fn shown<'a>(&self, view: &'a ChannelMetricsView) -> Option<&'a ChannelPost> {
        view.posts
            .iter()
            .find(|post| Some(post.post.publication.id) == self.picked)
            .or_else(|| view.ordered(self.order).into_iter().next())
    }

    /// The channel's totals: views (with their trend), likes, comments,
    /// shares where Instagram or TikTok report them, and the posts they
    /// come from.
    fn figures(&self, view: &ChannelMetricsView, cx: &App) -> Vec<Figure> {
        let bardo = self.bardo.read(cx);
        let totals = view.totals;
        let some = |n: Option<u64>| n.map_or_else(|| "—".into(), |n| metrics::count(bardo, n));
        let tracked = (totals.posts > 0).then_some(totals.views);
        let mut views = Figure::new(tr(bardo, Text::MetricViews), some(tracked));
        views.line = ViewsChart::of(&channel_readings(view))
            .map(|chart| views_chart::trend(&chart, 28., cx).into_any_element());
        let mut posts = Figure::new(
            tr(bardo, Text::PerformancePosts),
            view.posts.len().to_string(),
        );
        // The count of synced posts, unless it would repeat the figure.
        // Nothing was before the first sync.
        posts.beside = view.status.last_checked.is_some().then(|| {
            if !view.posts.is_empty() && view.status.tracked == view.posts.len() {
                tr(bardo, Text::PerformanceTrackedAll)
            } else {
                SharedString::from(bardo.text_with(
                    Text::counted(
                        view.status.tracked,
                        Text::PerformanceTrackedOne,
                        Text::PerformanceTracked,
                    ),
                    &[("n", &view.status.tracked.to_string())],
                ))
            }
        });
        // With the owner's numbers, they lead; likes and comments stay on
        // each post.
        if let Some(owner) = totals.owner {
            let mut figures = vec![
                Figure::new(
                    tr(bardo, Text::MetricEngagedViews),
                    metrics::count(bardo, owner.engaged_views),
                ),
                views,
                Figure::new(
                    tr(bardo, Text::MetricWatchTime),
                    bardo.watch_time(owner.minutes_watched),
                ),
            ];
            figures.extend(
                owner.revenue.map(|revenue| {
                    Figure::new(tr(bardo, Text::MetricRevenue), bardo.money(revenue))
                }),
            );
            figures.push(posts);
            return figures;
        }
        let mut figures = vec![
            views,
            Figure::new(tr(bardo, Text::MetricLikes), some(totals.likes)),
            Figure::new(tr(bardo, Text::MetricComments), some(totals.comments)),
        ];
        if totals.shares.is_some() {
            figures.push(Figure::new(
                tr(bardo, Text::MetricShares),
                some(totals.shares),
            ));
        }
        figures.push(posts);
        figures
    }

    /// Why the owner's numbers are missing, while the channel has YouTube
    /// posts: its account is not connected, or needs to reconnect.
    fn owner_notice(&self, view: &ChannelMetricsView, cx: &App) -> Option<Notice> {
        if view.status.with_key == 0 {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let (tone, short, text) = match view.owner_access {
            OwnerAccess::NotConnected => (
                Tone::Info,
                Text::AttentionOwnerConnect,
                Text::PerformanceOwnerNotConnected,
            ),
            OwnerAccess::ReconnectNeeded => (
                Tone::Warning,
                Text::AttentionOwnerReconnect,
                Text::PerformanceOwnerReconnect,
            ),
            OwnerAccess::NoAccount | OwnerAccess::Connected => return None,
        };
        Some(
            Notice::new(
                "metrics-owner",
                tone,
                tr(bardo, short),
                kit::words(text, bardo),
            )
            .actions(kit::way_action("metrics-owner-open", text, bardo)),
        )
    }

    /// Where syncing stands and "Sync now". What a sync reads is a
    /// sentence of the help, where an ⓘ stood after the button.
    fn toolbar(&self, view: &ChannelMetricsView, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let status = &view.status;
        h_flex()
            .gap_2()
            .items_center()
            .flex_wrap()
            .child(metrics::sync_state(bardo, status, "performance-sync", cx))
            .child(div().flex_1())
            .when(status.can_sync(), |row| {
                row.child(
                    kit::button(
                        "performance-sync-now",
                        tr(bardo, Text::MetricsSyncNow),
                        kit::Rank::Secondary,
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.sync_now(cx))),
                )
            })
            .into_any_element()
    }

    /// What the help menu says of the screen: what it shows, what a sync
    /// reads while a channel's posts are on screen, and what the numbers
    /// of the post beside the list mean.
    fn explain(&self, header: &mut Header, cx: &App) {
        let bardo = self.bardo.read(cx);
        let view = self.view.as_ref().filter(|view| !view.posts.is_empty());
        let inspected = view.and_then(|view| self.shown(view)).map(|post| {
            let drops = self.over.as_ref().is_some_and(|(_, over)| over.is_some());
            (&post.post, drops)
        });
        let chart = view.is_some_and(|view| view.history.len() >= CHART_FROM);
        let sentences = PerformanceHelp::of(view.is_some(), chart, inspected)
            .into_iter()
            .flat_map(|sentence| match sentence {
                PerformanceHelp::About => vec![(
                    tr(bardo, Text::PerformanceInfo),
                    guide::refs::PERFORMANCE_LINK,
                )],
                PerformanceHelp::Sync => vec![(
                    tr(bardo, Text::MetricsSyncHint),
                    guide::refs::PERFORMANCE_SYNC,
                )],
                PerformanceHelp::Chart => vec![(
                    tr(bardo, Text::PerformanceChartHelp),
                    guide::refs::PERFORMANCE_CHART,
                )],
                PerformanceHelp::Figure(figure) => metrics::explained(bardo, &[figure]),
            });
        header.help.explain_all(sentences.collect::<Vec<_>>());
    }

    /// Every linked post in the order picked: its picture, its project, its
    /// network, and its views against the most viewed one's.
    fn collection(&self, view: &ChannelMetricsView, cx: &mut Context<Self>) -> Collection {
        let shown = self.shown(view).map(|post| post.post.publication.id);
        let mut tiles = Vec::new();
        let most = view.posts.iter().filter_map(ChannelPost::views).max();
        for (ix, post) in view.ordered(self.order).into_iter().enumerate() {
            let id = post.post.publication.id;
            let bardo = self.bardo.read(cx);
            let mut tile = Tile::new(
                ("performance-post", ix),
                Rc::new(cx.listener(move |this, _: &ClickEvent, _, cx| this.pick(id, cx))),
            );
            let publication = &post.post.publication;
            tile.selected = shown == Some(id);
            tile.title = Some(SharedString::from(post.project_title.clone()));
            tile.picture = Some(
                kit::miniature_filling(
                    &self
                        .miniatures
                        .filling(self.pictures.get(&post.project).and_then(Option::as_ref))
                        .titled(&post.project_title),
                    cx,
                )
                .into_any_element(),
            );
            tile.text = Some(SharedString::from(format!(
                "{}{}{}",
                bardo.text(Text::NetworkName(publication.network())),
                kit::SEPARATOR,
                bardo.time_ago(publication.posted_at)
            )));
            tile.text_tip = Some(bardo.exact_time(publication.posted_at).into());
            tile.measure = post.views().map(|views| Measure {
                text: match views {
                    1 => tr(bardo, Text::MetricsOneView),
                    _ => bardo
                        .text_with(
                            Text::PerformanceTile,
                            &[("views", &bardo.compact_count(views))],
                        )
                        .into(),
                },
                share: views as f32 / most.unwrap_or(0).max(1) as f32,
            });
            if publication.missing_since.is_some() {
                tile.status = Some(
                    kit::chip(Tone::Warning, tr(bardo, Text::PublicationMissing), cx)
                        .into_any_element(),
                );
                tile.attention = true;
            }
            tiles.push(tile);
        }
        let bardo = self.bardo.read(cx);
        let mut collection = Collection::new(CollectionKind::List, "performance-posts");
        collection.controls = vec![
            div()
                .text_caption()
                .font_semibold()
                .text_color(look(cx).tokens.text2)
                .child(tr(bardo, Text::PerformancePosts))
                .into_any_element(),
        ];
        // One post has no order.
        if view.posts.len() > 1 {
            let screen = cx.entity().downgrade();
            collection.controls.push(
                kit::segmented(
                    "performance-order",
                    PostOrder::ALL.map(|order| tr(bardo, order.name())),
                    PostOrder::ALL.iter().position(|order| *order == self.order),
                    move |ix, _, cx| {
                        let order = PostOrder::ALL[*ix];
                        let _ = screen.update(cx, |screen, cx| screen.reorder(order, cx));
                    },
                    cx,
                )
                .into_any_element(),
            );
        }
        collection.tiles = tiles;
        collection.open_by_key(&self.list_keys, self.bardo.read(cx));
        collection
    }

    /// A channel with no post yet: what fills the place, and the way to it.
    fn no_posts(&self, cx: &App) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let empty = EmptyState::new(
            icons::destination(Destination::Performance),
            tr(bardo, Text::PerformanceEmpty),
        )
        .why(tr(bardo, Text::PerformanceEmptyWhy))
        .action(empties::open(
            bardo,
            Text::PerformanceOpenVideos,
            GuidePlace::Screen(Destination::Videos),
        ));
        empties::page(empty, cx)
    }

    /// The picked post: its state, its link, its numbers and history.
    fn inspector(&self, post: &ChannelPost, cx: &mut Context<Self>) -> Inspector {
        let bardo = self.bardo.read(cx);
        let publication = &post.post.publication;
        let link = publication.link.as_ref().map(|link| {
            let url = link.url().to_owned();
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    kit::well(cx)
                        .flex_1()
                        .min_w_0()
                        .text_caption()
                        .truncate()
                        .child(SharedString::from(url.clone())),
                )
                .child(
                    kit::button(
                        "performance-open-post",
                        tr(bardo, Text::PublicationOpen),
                        kit::Rank::Secondary,
                    )
                    .on_click(move |_, _, cx| cx.open_url(&url)),
                )
        });
        let title = div()
            .text_heading()
            .font_semibold()
            .child(SharedString::from(format!(
                "{} · {}",
                post.project_title,
                bardo.text(Text::NetworkName(publication.network()))
            )));
        let over = self.over.as_ref().and_then(|(_, over)| over.as_ref());
        let mut numbers =
            metrics::post_metrics(bardo, &post.post, over, "performance-post", cx).into_iter();
        // What tells which post this is and how it did: all of it in view
        // when the post is picked.
        let head = v_flex()
            .debug_selector(|| "performance-post-head".into())
            .relative()
            .gap_4()
            .child(title)
            .child(metrics::post_state(
                bardo,
                &post.post,
                "performance-post",
                cx,
            ))
            .children(link)
            .children(numbers.next())
            .child(kit::reveal_once(
                Rc::clone(&self.reveal_post),
                Some(&self.record_scroll),
            ));
        let mut body: Vec<AnyElement> = numbers.collect();
        if let Some(over) = over {
            let screen = cx.entity().downgrade();
            let project = over.project;
            let show: metrics::ShowDrop = Rc::new(move |at, _, cx| {
                let _ = screen.update(cx, |_, cx| cx.emit(OpenRetention { project, at }));
            });
            body.push(
                metrics::drops(
                    bardo,
                    over,
                    "performance-post",
                    Some(show),
                    Some(&self.record_scroll),
                    cx,
                )
                .into_any_element(),
            );
        }
        body.extend(metrics::history(bardo, &post.post, cx).map(IntoElement::into_any_element));
        let mut inspector = Inspector::new(Vec::new());
        inspector.wide = vec![layout::record_halves(head.into_any_element(), body, cx)];
        // Under the channel's figures and chart: a tour scrolls to it.
        inspector.scroll = Some(self.record_scroll.clone());
        inspector
    }

    /// The channel's views over the syncs: a chart, or with too few of
    /// them the numbers and when the chart starts.
    fn history_card(&self, view: &ChannelMetricsView, cx: &App) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let readings = channel_readings(view);
        let card = kit::card(cx)
            .debug_selector(|| "performance-history".into())
            .p_4()
            .gap_3()
            .child(
                div()
                    .text_body()
                    .font_semibold()
                    .child(tr(bardo, Text::PerformanceHistoryTitle)),
            );
        match ViewsChart::of(&readings) {
            Some(chart) => {
                let id = format!("performance-history-{}", view.channel);
                card.child(ViewsPlot::new(bardo, ElementId::Name(id.into()), chart, 120.).leading())
            }
            None => card
                .when(!readings.is_empty(), |card| {
                    card.child(metrics::readings(bardo, &readings, cx))
                })
                .child(muted(cx, tr(bardo, Text::PerformanceHistoryEmpty))),
        }
        .into_any_element()
    }
}

/// The channel's views at each sync, oldest first.
fn channel_readings(view: &ChannelMetricsView) -> Vec<ViewsReading> {
    view.history
        .iter()
        .map(|point| ViewsReading {
            at: point.at,
            views: point.totals.views,
        })
        .collect()
}

fn muted(cx: &App, text: SharedString) -> AnyElement {
    div()
        .text_body()
        .text_color(look(cx).tokens.text2)
        .child(text)
        .into_any_element()
}

impl EventEmitter<OpenRetention> for PerformanceScreen {}

impl Render for PerformanceScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.refresh_over(cx);
        let bardo = self.bardo.read(cx);
        let mut header = Header::place(bardo, Destination::Performance, cx);
        self.explain(&mut header, cx);
        if self.channels.is_empty() {
            let mut parts = ScreenParts::new(header);
            let empty =
                empties::no_channel(bardo, Destination::Performance, Text::PerformanceNoChannels);
            parts.content = vec![empties::page(empty, cx)];
            return layout::screen(parts, cx);
        }
        header.trail.push(
            // One channel is its name alone, no wider than it is.
            div()
                .when(self.channels.len() > 1, |pick| pick.w(kit::scaled(200.)))
                .child(kit::with_label(
                    tr(self.bardo.read(cx), Text::ResearchChannel),
                    kit::channel_pick(kit::select(&self.channel_select), &self.channels, cx),
                ))
                .into_any_element(),
        );
        let mut parts = ScreenParts::new(header);
        parts.notices = self
            .error
            .map(|error| kit::said(Tone::Danger, error, bardo, cx).into_any_element())
            .into_iter()
            .collect();
        let Some(view) = self.view.clone() else {
            return layout::screen(parts, cx);
        };
        parts.attention.about = "performance".into();
        parts.attention.notices = metrics::sync_notices(bardo, &view.status, "performance-sync");
        parts.attention.notices.extend(self.owner_notice(&view, cx));
        if view.posts.is_empty() {
            parts.content = vec![self.no_posts(cx)];
            return layout::screen(parts, cx);
        }
        // The figures and the chart under them fill the window (#985).
        parts.room = PageRoom::Filled;
        parts.summary = self.figures(&view, cx);
        parts.toolbar = Some(self.toolbar(&view, cx));
        parts.collection = Some(self.collection(&view, cx));
        parts.scroll = Some(self.record_scroll.clone());
        parts.inspector = self.shown(&view).map(|post| self.inspector(post, cx));
        parts.under_summary = vec![self.history_card(&view, cx)];
        layout::screen(parts, cx)
    }
}

#[cfg(test)]
mod chart_tests {
    use std::sync::Arc;
    use std::time::SystemTime;

    use bardo_app::bardo_domain::{
        ChannelDraft, Country, Insights, MetricsSnapshot, Network, NetworkAccountId, Niche,
        PostLink, Publication, PublicationKind, RenderId, ScenesForm, Theme, ThemeIdea, UiStyle,
        UiTheme, UiThemePreference,
    };
    use bardo_app::{Repositories, ShowcasePlace};
    use gpui_kit::{Bounds, Modifiers, Pixels, TestAppContext, VisualTestContext};

    use super::*;
    use crate::appearance::{self, Choices};
    use crate::headless;

    const DAY: Duration = Duration::from_secs(86_400);

    /// A channel with a post read once for each of `views`, a day apart.
    fn posted(repositories: &Repositories, bardo: &Bardo, views: &[u64], now: SystemTime) {
        let channel = bardo
            .create_channel(ChannelDraft {
                name: format!("Channel {}", views.len()),
                niche: "space history".into(),
                country: Country::UnitedStates,
                ..ChannelDraft::default()
            })
            .unwrap();
        let mut theme = Theme::suggested(
            channel.owner,
            channel.id,
            Niche::new("space history").unwrap(),
            ThemeIdea::new("Voices from Apollo 13", "").unwrap(),
            now,
            0,
            None,
        );
        repositories
            .themes
            .save_themes(std::slice::from_ref(&theme))
            .unwrap();
        let project = theme.approve(now).unwrap();
        repositories.themes.start_project(&theme, &project).unwrap();
        let first = now - DAY * views.len() as u32;
        let publication = Publication {
            id: PublicationId::new(),
            owner: channel.owner,
            project: project.id,
            account: NetworkAccountId::new(),
            network: Network::YouTube,
            render: RenderId::new(),
            link: Some(
                PostLink::parse(
                    Network::YouTube,
                    "https://www.youtube.com/watch?v=e2eArchive1",
                )
                .unwrap(),
            ),
            kind: PublicationKind::Manual,
            insights_id: None,
            posted_at: first,
            linked_at: first,
            checked_at: Some(now),
            missing_since: None,
        };
        repositories
            .publications
            .save_publication(&publication)
            .unwrap();
        let snapshots: Vec<_> = views
            .iter()
            .enumerate()
            .map(|(day, &views)| MetricsSnapshot {
                publication: publication.id,
                taken_at: first + DAY * day as u32,
                views,
                likes: None,
                comments: None,
                owner: None,
                insights: Insights::default(),
            })
            .collect();
        repositories
            .publications
            .save_sync(&[], &snapshots)
            .unwrap();
    }

    fn open<'a>(
        views: &[u64],
        width: f32,
        cx: &'a mut TestAppContext,
    ) -> (Entity<PerformanceScreen>, &'a mut VisualTestContext) {
        open_read(views, SystemTime::now(), width, cx)
    }

    /// [`open`], with the last reading a day before `now`.
    fn open_read<'a>(
        views: &[u64],
        now: SystemTime,
        width: f32,
        cx: &'a mut TestAppContext,
    ) -> (Entity<PerformanceScreen>, &'a mut VisualTestContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            let paper = UiThemePreference::fixed(UiTheme::Paper);
            appearance::init(UiStyle::Bancada, Choices::themed(paper), cx);
        });
        let repositories = headless::repositories();
        let kept = Repositories {
            themes: Arc::clone(&repositories.themes),
            publications: Arc::clone(&repositories.publications),
            ..headless::repositories()
        };
        let bardo = headless::over(repositories);
        posted(&kept, &bardo, views, now);
        let bardo = cx.new(|_| bardo);
        let (screen, cx) =
            cx.add_window_view(|window, cx| PerformanceScreen::new(bardo, window, cx));
        cx.simulate_resize(gpui_kit::size(kit::fixed(width), kit::fixed(1600.)));
        redraw(cx);
        (screen, cx)
    }

    fn redraw(cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    }

    fn at(name: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
        cx.debug_bounds(name)
            .unwrap_or_else(|| panic!("{name} is not on screen"))
    }

    #[gpui_kit::test]
    fn one_reading_is_a_number_with_no_chart(cx: &mut TestAppContext) {
        let (_, cx) = open(&[900], 1000., cx);
        assert!(cx.debug_bounds("performance-history").is_some());
        assert!(cx.debug_bounds("views-plot").is_none());
    }

    #[gpui_kit::test]
    fn two_readings_have_no_chart_either(cx: &mut TestAppContext) {
        let (_, cx) = open(&[900, 2_600], 1000., cx);
        assert!(cx.debug_bounds("views-plot").is_none());
    }

    fn figures_shown(cx: &mut VisualTestContext) -> bool {
        cx.debug_bounds("figure-Views").is_some()
    }

    #[gpui_kit::test]
    fn the_channels_chart_stands_between_its_figures_and_the_post(cx: &mut TestAppContext) {
        for width in [1000., crate::MIN_WIDTH] {
            let (_, cx) = open(&[900, 2_600, 5_000, 5_200], width, cx);
            let (figure, chart, post) = (
                at("figure-Views", cx),
                at("performance-history", cx),
                at("performance-post-head", cx),
            );
            assert!(figure.bottom() < chart.top(), "{figure:?} {chart:?}");
            assert!(chart.bottom() < post.top(), "{chart:?} {post:?}");
        }
    }

    #[gpui_kit::test]
    fn a_channel_with_no_post_shows_the_empty_place_alone(cx: &mut TestAppContext) {
        let (screen, cx) = open(&[900], 1000., cx);
        assert!(figures_shown(cx) && cx.debug_bounds("performance-history").is_some());
        screen.update(cx, |screen, cx| {
            screen.view.as_mut().unwrap().posts.clear();
            cx.notify();
        });
        redraw(cx);
        assert!(!figures_shown(cx));
        assert!(cx.debug_bounds("performance-history").is_none());
        assert!(cx.debug_bounds("performance-post-head").is_none());
        let empty = at("page-content", cx);
        assert!(
            empty.left() < kit::fixed(40.),
            "no list beside it: {empty:?}"
        );
    }

    /// A short window has the figures and the chart alone in view: a post
    /// picked in the list comes up under them.
    #[gpui_kit::test]
    fn a_picked_post_comes_into_view(cx: &mut TestAppContext) {
        let (screen, cx) = open(&[900, 2_600, 5_000, 5_200], 1000., cx);
        let bottom = kit::fixed(420.);
        cx.simulate_resize(gpui_kit::size(kit::fixed(1000.), bottom));
        redraw(cx);
        assert!(at("performance-post-head", cx).bottom() > bottom, "at rest");
        screen.update(cx, |screen, cx| {
            let id = screen.view.as_ref().unwrap().posts[0].post.publication.id;
            screen.pick(id, cx);
        });
        redraw(cx);
        redraw(cx);
        assert!(at("performance-post-head", cx).bottom() <= bottom);
    }

    /// Palco left each figure a line of its own at 640 px. In English
    /// alone: the tests' font is wider than the app's.
    #[gpui_kit::test]
    fn a_narrow_window_has_the_figures_two_by_two(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let (shell, cx) = crate::attention_tests::shell_on(folder.path(), cx);
        cx.simulate_resize(gpui_kit::size(kit::fixed(640.), kit::fixed(600.)));
        for style in UiStyle::ALL {
            shell.update_in(cx, |shell, window, cx| {
                layout::show(*style, ScenesForm::Table, cx);
                let place = GuidePlace::Screen(Destination::Performance);
                shell.show_place(ShowcasePlace::Place(place), window, cx);
            });
            cx.run_until_parked();
            let (first, second) = (at("figure-Views", cx), at("figure-Likes", cx));
            assert_eq!(first.top(), second.top(), "{style:?} {first:?} {second:?}");
            assert!(first.right() < second.left(), "{style:?}");
        }
    }

    /// The card's chart is drawn last, so its bounds are the ones kept.
    fn chart_fills_its_card(views: &[u64], width: f32, cx: &mut TestAppContext) {
        let (_, cx) = open(views, width, cx);
        let card = at("performance-history", cx);
        let (plot, first, last) = (
            at("views-plot", cx),
            at("views-first", cx),
            at("views-last", cx),
        );
        let near = |a: Pixels, b: Pixels| (a - b).abs() < kit::fixed(1.);
        assert!(card.right() - plot.right() < kit::fixed(24.), "to the edge");
        assert!(plot.size.width > card.size.width * 0.7, "{plot:?} {card:?}");
        assert!(near(first.left(), plot.left()), "{first:?} under {plot:?}");
        assert!(near(last.right(), plot.right()), "{last:?} under {plot:?}");
    }

    /// Both ends say a date once they are over a week old: longer than an
    /// age, and still inside a narrow card (#879).
    #[gpui_kit::test]
    fn two_old_readings_keep_their_dates_in_a_narrow_card(cx: &mut TestAppContext) {
        let read = SystemTime::now() - DAY * 9;
        let views = [900, 2_600, 5_000, 5_200, 5_300];
        let (_, cx) = open_read(&views, read, crate::MIN_WIDTH - 48., cx);
        let (card, plot) = (at("performance-history", cx), at("views-plot", cx));
        let (first, last) = (at("views-first", cx), at("views-last", cx));
        let said = format!("{first:?} {last:?} under {plot:?} in {card:?}");
        assert!(last.right() <= plot.right() + kit::fixed(1.), "{said}");
        assert!(first.right() < last.left(), "{said}");
    }

    #[gpui_kit::test]
    fn five_readings_fill_the_card(cx: &mut TestAppContext) {
        chart_fills_its_card(&[900, 2_600, 5_000, 5_200, 5_300], 1000., cx);
    }

    #[gpui_kit::test]
    fn sixty_readings_fill_a_narrow_card(cx: &mut TestAppContext) {
        let views: Vec<u64> = (0..60).map(|day| day * 100).collect();
        chart_fills_its_card(&views, crate::MIN_WIDTH - 48., cx);
    }

    #[gpui_kit::test]
    fn the_pointer_and_the_keyboard_read_any_reading(cx: &mut TestAppContext) {
        let (_, cx) = open(&[900, 2_600, 5_000, 5_200, 5_300], 1000., cx);
        let plot = at("views-plot", cx);
        assert!(cx.debug_bounds("views-at-4").is_some(), "the last, at rest");

        let second = gpui_kit::point(plot.left() + plot.size.width * 0.27, plot.center().y);
        cx.simulate_mouse_move(second, None, Modifiers::default());
        redraw(cx);
        assert!(cx.debug_bounds("views-at-1").is_some());

        // A click gives it the keyboard, which goes on from there.
        cx.simulate_click(second, Modifiers::default());
        cx.simulate_keystrokes("left");
        redraw(cx);
        assert!(cx.debug_bounds("views-at-0").is_some());
        cx.simulate_keystrokes("end");
        redraw(cx);
        assert!(cx.debug_bounds("views-at-4").is_some());
    }

    #[gpui_kit::test]
    fn ordering_the_list_keeps_the_open_post(cx: &mut TestAppContext) {
        let (screen, cx) = open(&[900], 1000., cx);
        screen.update(cx, |screen, cx| {
            let open = |screen: &PerformanceScreen| {
                let view = screen.view.as_ref().unwrap();
                screen.shown(view).unwrap().post.publication.id
            };
            // A newer post with fewer views.
            let view = screen.view.as_mut().unwrap();
            let mut newer = view.posts[0].clone();
            newer.post.publication.id = PublicationId::new();
            newer.post.history[0].views = 10;
            view.posts.insert(0, newer);
            let before = open(screen);
            screen.reorder(PostOrder::MostViewed, cx);
            assert_eq!(open(screen), before);
            screen.picked = None;
            assert_ne!(open(screen), before, "else the list's first");
        });
    }
}
