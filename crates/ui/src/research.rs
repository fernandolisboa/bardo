//! Research screen: pick a channel, type seed niches, run research and read
//! the ranked results with the numbers behind each score. Research runs as
//! a job in `bardo_app`; this view polls the job revision and re-reads the
//! results when it moves, so the UI thread never waits on YouTube.

use crate::empties;
use crate::icons;
use crate::parts::Fact;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use bardo_app::bardo_domain::{
    Channel, ChannelId, JobState, Niche, NicheScores, NicheSeedError, Score, VideoFormat,
};
use bardo_app::{
    Bardo, Control, Destination, NicheResearchView, NicheResult, NicheRow, ResearchLead, Text,
    TourAnchor,
};
use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, EventEmitter, ScrollHandle, SharedString, Subscription,
    Task, Window, div,
};

use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::parts::{
    Action, Collection, CollectionKind, EmptyState, FormField, Header, Inspector, ScreenParts,
};
use crate::shell::tr;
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

fn channel_choices(channels: &[Channel]) -> SearchableVec<ChannelChoice> {
    SearchableVec::new(
        channels
            .iter()
            .map(|channel| ChannelChoice {
                id: channel.id,
                title: SharedString::from(channel.details.name().to_owned()),
            })
            .collect::<Vec<_>>(),
    )
}

/// *Suggest ideas* on a result: Themes with this channel and niche (#857),
/// and the format whose results are on screen (#859).
pub struct OpenNicheIdeas {
    pub channel: ChannelId,
    pub niche: Niche,
    pub format: VideoFormat,
}

impl EventEmitter<OpenNicheIdeas> for ResearchScreen {}

/// Which uploads a result measured, or, for one of any length, that
/// research can now measure `wanted` alone.
pub fn measured(bardo: &Bardo, format: Option<VideoFormat>, wanted: VideoFormat) -> SharedString {
    match format {
        Some(format) => tr(bardo, Text::ResearchMeasured(format)),
        None => {
            let wanted = bardo.text(Text::VideoFormatBrief(wanted));
            bardo
                .text_with(Text::ResearchAnyLength, &[("format", &wanted)])
                .into()
        }
    }
}

pub struct ResearchScreen {
    bardo: Entity<Bardo>,
    /// How far the inspector is scrolled, so a tour brings what it lights
    /// into view.
    panel_scroll: ScrollHandle,
    channels: Vec<Channel>,
    channel_select: ChannelSelect,
    selected: Option<ChannelId>,
    /// The format to research when it is not the channel's own.
    other_format: Option<VideoFormat>,
    seeds: Entity<TextareaState>,
    /// The niches typed for a channel that is not on screen and not
    /// researched yet (#1007): they are back in the field with the channel.
    kept: HashMap<ChannelId, SharedString>,
    view: Option<NicheResearchView>,
    /// Quota a run and a refresh would spend with the typed seeds; `None`
    /// while the seeds are invalid.
    cost: Option<(u32, u32)>,
    seed_errors: Vec<NicheSeedError>,
    error: Option<Text>,
    /// When the last run was asked for, while what it answers is about what
    /// is on screen: one that measures nothing says so (#1019).
    asked: Option<SystemTime>,
    /// Brings what it says into view: in a small window it is under the fold.
    reveal_kept: Rc<Cell<bool>>,
    revision: u64,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl ResearchScreen {
    pub fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let channel_select =
            cx.new(|cx| SelectState::new(SearchableVec::new(Vec::new()), None, window, cx));
        let seeds = cx.new(|cx| TextareaState::new(window, cx).auto_grow(6, 14));
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                if this.update(cx, |this, cx| this.poll(cx)).is_err() {
                    break;
                }
            }
        });
        let subscriptions = vec![
            cx.subscribe_in(
                &channel_select,
                window,
                |this, _, event: &SelectEvent<SearchableVec<ChannelChoice>>, window, cx| {
                    let SelectEvent::Confirm(Some(id)) = event else {
                        return;
                    };
                    if this.selected != Some(*id) {
                        this.select(*id, window, cx);
                    }
                },
            ),
            cx.subscribe(&seeds, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.seed_errors.clear();
                    this.error = None;
                    this.asked = None;
                    this.update_cost(cx);
                    cx.notify();
                }
            }),
            cx.observe_in(&bardo, window, |this, _, window, cx| {
                this.relabel(window, cx)
            }),
        ];
        let revision = bardo.read(cx).jobs_revision();
        let mut screen = Self {
            bardo,
            panel_scroll: ScrollHandle::new(),
            channels: Vec::new(),
            channel_select,
            selected: None,
            other_format: None,
            seeds,
            kept: HashMap::new(),
            view: None,
            cost: None,
            seed_errors: Vec::new(),
            error: None,
            asked: None,
            reveal_kept: Rc::default(),
            revision,
            _poll: poll,
            _subscriptions: subscriptions,
        };
        screen.relabel(window, cx);
        screen.reload_channels(window, cx);
        screen
    }

    /// Whether the channel has research results to show: the screen
    /// offers its tour only then.
    pub fn has_content(&self) -> bool {
        self.view
            .as_ref()
            .is_some_and(|view| view.rows.iter().any(|row| row.result.is_some()))
    }

    /// Picks `channel` in the list, as a click on it does.
    #[cfg(test)]
    pub(crate) fn pick_channel_for_tests(
        &self,
        channel: ChannelId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.channel_select.update(cx, |select, cx| {
            select.set_selected_value(&channel, window, cx);
            cx.emit(SelectEvent::Confirm(Some(channel)));
        });
    }

    #[cfg(test)]
    pub(crate) fn seeds_for_tests(&self) -> Entity<TextareaState> {
        self.seeds.clone()
    }

    fn relabel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = tr(self.bardo.read(cx), Text::ResearchSeedsPlaceholder);
        self.seeds.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx)
        });
        cx.notify();
    }

    /// Re-reads the channels (they change on the channels screen) and keeps
    /// the selection when the channel still exists.
    pub fn reload_channels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A message from the last visit may no longer hold (e.g. a key was
        // saved meanwhile).
        self.error = None;
        self.asked = None;
        self.seed_errors.clear();
        self.channels = self.bardo.read(cx).channels().unwrap_or_default();
        let choices = channel_choices(&self.channels);
        let keep = self
            .selected
            .filter(|id| self.channels.iter().any(|c| c.id == *id));
        let target = keep.or_else(|| self.channels.first().map(|c| c.id));
        self.channel_select.update(cx, |select, cx| {
            select.set_items(choices, window, cx);
            if let Some(id) = target {
                select.set_selected_value(&id, window, cx);
            }
        });
        match (target, keep) {
            // A kept channel may have a new market: reload its results, but
            // keep what the user typed.
            (Some(_), Some(_)) => {
                self.load(cx);
                self.update_cost(cx);
            }
            (Some(id), None) => self.select(id, window, cx),
            (None, _) => {
                self.keep_typed(cx);
                self.selected = None;
                self.view = None;
            }
        }
        cx.notify();
    }

    fn select(&mut self, id: ChannelId, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_typed(cx);
        self.selected = Some(id);
        self.other_format = None;
        self.seed_errors.clear();
        self.error = None;
        self.asked = None;
        self.load(cx);
        let text = (self.kept.remove(&id)).unwrap_or_else(|| self.researched().into());
        self.seeds
            .update(cx, |input, cx| input.set_value(text, window, cx));
        self.update_cost(cx);
        cx.notify();
    }

    /// The niches of the last run, a line each.
    fn researched(&self) -> String {
        let seeds = self.view.iter().flat_map(|view| &view.seeds);
        seeds.map(Niche::label).collect::<Vec<_>>().join("\n")
    }

    /// Before another channel's niches take the field: what was typed for
    /// the one on screen and not researched stays with it. Nothing to ask,
    /// since only a run saves niches, and a run spends quota.
    fn keep_typed(&mut self, cx: &App) {
        let Some(id) = self.selected else {
            return;
        };
        let typed = self.seeds.read(cx).value();
        if typed.trim() != self.researched().trim() {
            self.kept.insert(id, typed);
        }
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected else {
            return;
        };
        match self.bardo.read(cx).niche_research(id, self.other_format) {
            Ok(view) => self.view = Some(view),
            Err(_) => {
                self.view = None;
                self.error = Some(Text::ResearchNotLoaded);
            }
        }
    }

    /// Shows `channel`'s results for `format`, asked for on Themes (#859).
    /// The niches typed for a channel already on screen stay.
    pub fn show_format(
        &mut self,
        channel: ChannelId,
        format: VideoFormat,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected != Some(channel) {
            self.channel_select.update(cx, |select, cx| {
                select.set_selected_value(&channel, window, cx)
            });
            self.select(channel, window, cx);
        }
        self.pick_format(format, cx);
        // Its run is in the inspector.
        layout::show_in_inspector(Destination::Research, cx);
    }

    /// The results of `format`, and what a run for it would cost. The
    /// channel's own is kept as no pick, so it follows the channel.
    fn pick_format(&mut self, format: VideoFormat, cx: &mut Context<Self>) {
        let own = self.view.as_ref().map(|view| view.channel_format);
        self.other_format = Some(format).filter(|format| Some(*format) != own);
        self.error = None;
        self.asked = None;
        self.load(cx);
        self.update_cost(cx);
        cx.notify();
    }

    fn typed_seeds(&self, cx: &App) -> Vec<String> {
        self.seeds
            .read(cx)
            .value()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn update_cost(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected else {
            self.cost = None;
            return;
        };
        let seeds = self.typed_seeds(cx);
        let bardo = self.bardo.read(cx);
        self.cost = bardo
            .research_cost(id, self.other_format, &seeds, false)
            .and_then(|run| {
                Ok((
                    run,
                    bardo.research_cost(id, self.other_format, &seeds, true)?,
                ))
            })
            .ok();
    }

    /// Results and the job's progress change while research runs.
    fn poll(&mut self, cx: &mut Context<Self>) {
        let revision = self.bardo.read(cx).jobs_revision();
        if revision != self.revision {
            self.revision = revision;
            self.load(cx);
            self.update_cost(cx);
            cx.notify();
        }
    }

    fn run(&mut self, refresh: bool, cx: &mut Context<Self>) {
        let Some(id) = self.selected else {
            return;
        };
        let seeds = self.typed_seeds(cx);
        self.asked = None;
        let asked = SystemTime::now();
        match self
            .bardo
            .read(cx)
            .run_niche_research(id, self.other_format, &seeds, refresh)
        {
            Ok(_) => {
                self.seed_errors.clear();
                self.error = None;
                self.asked = Some(asked);
                self.reveal_kept.set(true);
            }
            Err(error) => {
                self.seed_errors = error.seed_errors().to_vec();
                self.error = Some(error.message());
            }
        }
        self.load(cx);
        cx.notify();
    }

    fn render_editor(&self, on_seeds: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let market = self.view.as_ref().map(|view| {
            format!(
                "{} · {}",
                bardo.text(Text::CountryName(view.market.country)),
                bardo.text(Text::ContentLanguageName(view.market.language)),
            )
        });
        let format = self.view.as_ref().map(|view| {
            let said = if view.format == view.channel_format {
                tr(bardo, Text::ResearchMeasured(view.format))
            } else {
                let own = bardo.text(Text::VideoFormatBrief(view.channel_format));
                SharedString::from(format!(
                    "{}. {}",
                    bardo.text(Text::ResearchMeasured(view.format)),
                    bardo.text_with(Text::ResearchOtherFormat, &[("format", &own)]),
                ))
            };
            kit::anchor(
                TourAnchor::Control(Control::ResearchFormat),
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_body()
                            .font_semibold()
                            .child(tr(bardo, Text::ResearchFormat)),
                    )
                    .child(kit::with_label(
                        tr(bardo, Text::ResearchFormat),
                        kit::segmented(
                            "research-format",
                            VideoFormat::ALL
                                .map(|format| tr(bardo, Text::VideoFormatBrief(format))),
                            VideoFormat::ALL
                                .iter()
                                .position(|format| *format == view.format),
                            cx.listener(|this, picked: &usize, _, cx| {
                                if let Some(format) = VideoFormat::ALL.get(*picked) {
                                    this.pick_format(*format, cx);
                                }
                            }),
                            cx,
                        ),
                    ))
                    .child(
                        div()
                            .text_caption()
                            .text_color(theme.muted_foreground)
                            .child(said),
                    ),
            )
        });
        let running = self
            .view
            .as_ref()
            .and_then(|view| view.job.as_ref())
            .is_some_and(|job| job.state().is_active());

        let cost = self
            .cost
            .map(|(run, _)| SharedString::from(bardo.research_cost_text(run)));
        let refresh_label = match self.cost {
            Some((_, all)) => SharedString::from(bardo.refresh_research_text(all)),
            None => tr(bardo, Text::RefreshResearch),
        };
        let messages: Vec<AnyElement> = self
            .seed_errors
            .iter()
            .map(|error| Text::NicheSeedError(*error))
            .chain(self.error.filter(|_| self.seed_errors.is_empty()))
            .map(|text| kit::said(Tone::Danger, text, bardo, cx).into_any_element())
            .collect();

        v_flex()
            .gap_3()
            .child(kit::anchor(
                TourAnchor::Control(Control::ResearchChannel),
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_body()
                            .font_semibold()
                            .child(tr(bardo, Text::ResearchChannel)),
                    )
                    .child(kit::with_label(
                        tr(bardo, Text::ResearchChannel),
                        kit::channel_pick(kit::select(&self.channel_select), &self.channels, cx),
                    ))
                    .children(market.map(|market| {
                        div()
                            .text_caption()
                            .text_color(theme.muted_foreground)
                            .child(SharedString::from(market))
                    })),
            ))
            .children(format)
            .child(kit::anchor(
                TourAnchor::Control(Control::ResearchSeeds),
                // The seeds' info mark went (#403): its text is the
                // field's hint, under it while it holds the focus.
                kit::form_field(
                    FormField::new(tr(bardo, Text::ResearchSeeds), kit::text_area(&self.seeds))
                        .hint(guide::hint(
                            bardo,
                            tr(bardo, Text::ResearchSeedsHint),
                            guide::refs::RESEARCH_SEEDS,
                            on_seeds,
                        )),
                    (0, 0),
                    None,
                    cx,
                )
                .children(messages),
            ))
            // A running job shows its progress instead of the buttons.
            .when(!running, |editor| {
                editor.child(kit::anchor(
                    TourAnchor::Control(Control::ResearchRun),
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            kit::button(
                                "run-research",
                                tr(bardo, Text::RunResearch),
                                kit::lead_if(
                                    self.leads(cx) == Some(ResearchLead::Run),
                                    kit::Lead::NextStep,
                                ),
                            )
                            .on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| this.run(false, cx)),
                            ),
                        )
                        .child({
                            // *Update all* with what it costs, beside its
                            // mark; where that does not fit the column, the
                            // short label, the cost in its tooltip (#636).
                            let refresh = |id: &'static str, label: SharedString| {
                                let button = kit::button(id, label, kit::Rank::Secondary).on_click(
                                    cx.listener(|this, _: &ClickEvent, _, cx| this.run(true, cx)),
                                );
                                match &cost {
                                    Some(cost) => kit::with_mark(
                                        button.max_w_full(),
                                        guide::info(
                                            bardo,
                                            "research-cost-info",
                                            cost.clone(),
                                            guide::refs::RESEARCH_RUN,
                                        ),
                                    ),
                                    None => {
                                        h_flex().min_w_0().max_w_full().child(button.max_w_full())
                                    }
                                }
                            };
                            let whole = refresh("refresh-research", refresh_label.clone());
                            let short =
                                refresh("refresh-research-short", tr(bardo, Text::RefreshResearch))
                                    .id("refresh-research-tip")
                                    .tooltip(kit::tip(refresh_label));
                            kit::first_fitting(vec![
                                whole.into_any_element(),
                                short.into_any_element(),
                            ])
                        }),
                ))
            })
            .children(self.render_job(cx))
    }

    /// Progress of a running research job, why the last one stopped, or that
    /// it measured nothing.
    fn render_job(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let job = self.view.as_ref()?.job.as_ref()?;
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        match job.state() {
            JobState::Queued | JobState::Running => {
                let percent = job.progress().percent();
                Some(
                    v_flex()
                        .gap_1()
                        .child(div().text_body().child(tr(bardo, Text::ResearchRunning)))
                        .child(
                            h_flex()
                                .gap_2()
                                .child(div().flex_1().child(kit::progress(
                                    "research-progress",
                                    f32::from(percent),
                                    None,
                                    cx,
                                )))
                                .child(
                                    div()
                                        .text_caption()
                                        .text_color(theme.muted_foreground)
                                        .child(SharedString::from(format!("{percent}%"))),
                                ),
                        )
                        .into_any_element(),
                )
            }
            JobState::Failed => {
                let failure = job.failure()?;
                Some(
                    v_flex()
                        .gap_1()
                        .child(kit::notice(
                            Tone::Danger,
                            tr(bardo, Text::ResearchStopped),
                            cx,
                        ))
                        .child(kit::failure(
                            "research-failure-details",
                            tr(bardo, Text::JobFailureKindName(failure.kind)),
                            tr(bardo, Text::Details),
                            failure.detail.clone(),
                        ))
                        .into_any_element(),
                )
            }
            JobState::Done => {
                let view = self.view.as_ref()?;
                let oldest = view.kept_since(self.asked?)?;
                let text =
                    Text::counted(view.rows.len(), Text::ResearchKeptOne, Text::ResearchKept);
                // "1 h ago" stays on one line.
                let when = bardo.time_ago(oldest).replace(' ', "\u{a0}");
                let said = bardo.text_with(text, &[("when", &when)]);
                let said = kit::notice(Tone::Info, said, cx)
                    .relative()
                    .child(kit::reveal_once(
                        Rc::clone(&self.reveal_kept),
                        Some(&self.panel_scroll),
                    ))
                    .debug_selector(|| "research-kept".into());
                Some(kit::dated("research-kept", said, bardo, oldest).into_any_element())
            }
            JobState::Cancelled => None,
        }
    }

    /// Nothing was researched and no niche is typed: the empty list's
    /// button leads, and running the research does from the first word on.
    fn begins(&self, cx: &App) -> bool {
        self.view.as_ref().is_some_and(|view| view.rows.is_empty())
            && self.seeds.read(cx).value().trim().is_empty()
    }

    /// What comes next once there is something to research; `None` while
    /// the empty list's button leads.
    fn leads(&self, cx: &App) -> Option<ResearchLead> {
        let rows = self.view.as_ref().map_or(&[][..], |view| &view.rows);
        (!self.begins(cx)).then(|| ResearchLead::of(rows, &self.typed_seeds(cx)))
    }

    /// The niches, ranked, as a feed of result cards.
    fn collection(&self, cx: &mut Context<Self>) -> Collection {
        let bardo = self.bardo.read(cx);
        let mut collection = Collection::new(CollectionKind::Feed, "research-results");
        collection.controls =
            vec![kit::section_heading(tr(bardo, Text::ResearchResultsTitle)).into_any_element()];
        let leads = self.leads(cx);
        collection.cards = self
            .view
            .iter()
            .flat_map(|view| view.rows.iter())
            .enumerate()
            .map(|(ix, row)| self.render_row(ix, row, leads == Some(ResearchLead::Ideas(ix)), cx))
            .collect();
        if collection.cards.is_empty() && self.view.is_some() {
            let bardo = self.bardo.read(cx);
            let empty = EmptyState::new(
                icons::destination(Destination::Research),
                tr(bardo, Text::ResearchEmpty),
            )
            .why(tr(bardo, Text::ResearchEmptyWhy))
            // The field is in the panel beside, which may be put away.
            .action(Action::on(
                "research-enter-niches",
                tr(bardo, Text::ResearchEnterNiches),
                kit::lead_if(self.begins(cx), kit::Lead::NextStep),
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    layout::show_in_inspector(Destination::Research, cx);
                    this.seeds.update(cx, |seeds, cx| seeds.focus(window, cx));
                }),
            ));
            collection.empty = Some(empties::page(empty, cx));
        }
        collection
    }

    fn render_row(
        &self,
        ix: usize,
        row: &NicheRow,
        leads: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let scores = row.result.as_ref().and_then(|result| result.scores);

        // The rank has a column of its own; the title, then the scores,
        // wrap beside it, the scores whole each (#636).
        let header = h_flex()
            .gap_2()
            .items_start()
            .child(
                div()
                    .flex_none()
                    .text_heading()
                    .text_color(theme.muted_foreground)
                    .child(SharedString::from(format!("{}.", ix + 1))),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .flex_wrap()
                    .justify_between()
                    .items_center()
                    .gap_x_3()
                    .gap_y_1()
                    .child(
                        div()
                            .min_w_0()
                            .max_w_full()
                            .text_heading()
                            .font_semibold()
                            .child(SharedString::from(row.niche.label().to_owned())),
                    )
                    .children(scores.map(|scores| {
                        div()
                            .min_w_0()
                            .max_w_full()
                            .child(score_tags(bardo, scores, cx))
                    })),
            );

        let body: AnyElement = match &row.result {
            None => muted(cx, tr(bardo, Text::ResearchNotFetched)),
            Some(result) => self.render_result(result, cx),
        };
        let shown = self.view.as_ref().map(|view| view.format);
        let ideas = self
            .selected
            .filter(|_| row.result.is_some())
            .zip(shown)
            .map(|(channel, format)| {
                let niche = row.niche.clone();
                div()
                    .flex()
                    .debug_selector(move || format!("niche-ideas-{ix}"))
                    .child(
                        kit::button(
                            ("niche-ideas", ix),
                            tr(self.bardo.read(cx), Text::ResearchSuggestIdeas),
                            kit::lead_if(leads, kit::Lead::NextStep),
                        )
                        .on_click(cx.listener(
                            move |_, _: &ClickEvent, _, cx| {
                                cx.emit(OpenNicheIdeas {
                                    channel,
                                    niche: niche.clone(),
                                    format,
                                })
                            },
                        )),
                    )
            });

        kit::about(kit::card(cx), ("niche", ix), row.niche.label().to_owned())
            .p_3()
            .gap_2()
            .child(header)
            .child(body)
            .children(ideas)
            .into_any_element()
    }

    fn render_result(&self, result: &NicheResult, cx: &App) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let stats = &result.statistics;
        let count = |n: Option<u64>| n.map_or_else(|| "—".to_owned(), |n| bardo.compact_count(n));

        let mut sample = SharedString::from(bardo.text_with(
            Text::ResearchSample,
            &[
                ("videos", &stats.sample_size.to_string()),
                ("channels", &stats.channels.to_string()),
            ],
        ));
        let fetched = SharedString::from(format!(
            "{} {}",
            bardo.text(Text::ResearchFetched),
            bardo.time_ago(result.fetched_at)
        ));
        if stats.sample_size == 0 {
            sample = tr(bardo, Text::ResearchNoUploads);
        }

        let figures = [
            (
                Text::ResearchUploads,
                format!("≈{}", bardo.compact_count(stats.upload_volume)),
            ),
            (Text::ResearchMedianViews, count(stats.median_views)),
            (Text::ResearchViewsPerDay, count(stats.median_views_per_day)),
            (
                Text::ResearchMedianSubscribers,
                count(stats.median_subscribers),
            ),
            (
                Text::ResearchSmallChannels,
                stats
                    .small_channel_percent
                    .map_or_else(|| "—".to_owned(), |percent| format!("{percent}%")),
            ),
        ];

        v_flex()
            .gap_2()
            .when(stats.sample_size > 0, |body| {
                body.child(
                    h_flex()
                        .flex_wrap()
                        .gap_x_6()
                        .gap_y_2()
                        .children(figures.map(|(label, value)| {
                            v_flex()
                                .gap(kit::scaled(2.))
                                .child(
                                    div()
                                        .text_caption()
                                        .text_color(theme.muted_foreground)
                                        .child(tr(bardo, label)),
                                )
                                .child(
                                    div()
                                        .text_body()
                                        .font_semibold()
                                        .child(SharedString::from(value)),
                                )
                        })),
                )
            })
            // The panel says which uploads the numbers are of; a card only
            // that its own are of others (#975).
            .children(
                self.view
                    .as_ref()
                    .filter(|view| result.format != Some(view.format))
                    .map(|view| {
                        div()
                            .text_caption()
                            .text_color(theme.muted_foreground)
                            .debug_selector(|| "niche-measured".into())
                            .child(measured(bardo, result.format, view.format))
                    }),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_x_3()
                    .gap_y_1()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(div().child(sample))
                    .child(kit::dated(
                        "niche-fetched",
                        div().child(fetched),
                        bardo,
                        result.fetched_at,
                    ))
                    .when(!result.fresh, |line| {
                        line.child(kit::chip(Tone::Warning, tr(bardo, Text::ResearchStale), cx))
                    }),
            )
            .into_any_element()
    }
}

fn muted(cx: &App, text: SharedString) -> AnyElement {
    div()
        .text_body()
        .text_color(cx.theme().muted_foreground)
        .child(text)
        .into_any_element()
}

/// Opportunity (the ranking key) stands out; competition and trend sit
/// beside it.
fn score_tags(bardo: &Bardo, scores: NicheScores, cx: &App) -> impl IntoElement {
    let fact = |label: Text, score: Score| {
        Fact::labeled(tr(bardo, label), score.value().to_string()).figure()
    };
    kit::facts(
        &[
            fact(Text::ResearchOpportunity, scores.opportunity()),
            fact(Text::ResearchCompetition, scores.competition),
            fact(Text::ResearchTrend, scores.trend),
        ],
        cx,
    )
}

#[cfg(test)]
impl ResearchScreen {
    pub(crate) fn run_for_tests(&mut self, cx: &mut Context<Self>) {
        self.run(false, cx);
    }

    pub(crate) fn type_for_tests(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let typed = format!("{}\n{text}", self.seeds.read(cx).value());
        self.seeds.update(cx, |seeds, cx| {
            seeds.set_value(typed, window, cx);
            // As typing does; `set_value` says nothing.
            cx.emit(InputEvent::Change);
        });
    }
}

impl Render for ResearchScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let on_seeds = kit::holds_focus(&self.seeds, window, cx);
        let bardo = self.bardo.read(cx);
        let mut header = Header::place(bardo, Destination::Research, cx);
        // The mark beside the results' title went (#403): what the scores
        // mean is a sentence of the help menu.
        header.help.explain(
            tr(bardo, Text::ResearchScoresHint),
            Some(guide::refs::RESEARCH_SCORES),
        );
        if self.channels.is_empty() {
            let mut parts = ScreenParts::new(header);
            let empty = empties::no_channel(bardo, Destination::Research, Text::ResearchNoChannels);
            parts.content = vec![empties::page(empty, cx)];
            return layout::screen(parts, cx);
        }
        let mut parts = ScreenParts::new(header);
        parts.collection = Some(self.collection(cx));
        let opener = tr(self.bardo.read(cx), Text::InspectorResearch);
        let mut inspector =
            Inspector::new(vec![self.render_editor(on_seeds, cx).into_any_element()])
                .opened_by(opener);
        inspector.scroll = Some(self.panel_scroll.clone());
        parts.inspector = Some(inspector);
        layout::screen(parts, cx)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::sync::Arc;

    use bardo_app::bardo_domain::{
        ChannelDraft, MarketSample, NicheResearch, NicheSeeds, UiStyle, UiTheme, UiThemePreference,
        UploadSample,
    };
    use gpui_kit::{Modifiers, TestAppContext};

    use super::*;
    use crate::appearance::{self, Choices};
    use crate::headless;
    use crate::themes::ThemesScreen;

    /// Two channels of two niches each, all researched for Shorts, and the
    /// first niche of the second for long videos too.
    #[gpui_kit::test]
    fn suggest_ideas_lands_on_the_niche_and_a_format_shows_its_own_results(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            let paper = UiThemePreference::fixed(UiTheme::Paper);
            appearance::init(UiStyle::Bancada, Choices::themed(paper), cx);
        });
        let repositories = headless::repositories();
        let research = Arc::clone(&repositories.research);
        let bardo = headless::over(repositories);
        let niches = ["space history", "deep sea"];
        let channels = ["First", "Second"].map(|name| {
            bardo
                .create_channel(ChannelDraft {
                    name: name.into(),
                    ..ChannelDraft::default()
                })
                .unwrap()
        });
        let save = |channel: &Channel, niche: &str, format, views| {
            let now = SystemTime::now();
            let result = NicheResearch {
                owner: channel.owner,
                niche: Niche::new(niche).unwrap(),
                market: channel.details.market(),
                format: Some(format),
                fetched_at: now,
                sample: MarketSample {
                    upload_volume: 100,
                    uploads: vec![UploadSample {
                        channel_id: "UCx".into(),
                        published_at: now - Duration::from_secs(86_400),
                        views,
                        channel_subscribers: None,
                    }],
                },
            };
            research.save(&result).unwrap();
        };
        for channel in &channels {
            let seeds = NicheSeeds::parse(&niches).unwrap();
            research.set_seeds(channel.id, &seeds).unwrap();
            save(channel, niches[0], VideoFormat::Short, 90_000);
            save(channel, niches[1], VideoFormat::Short, 10);
        }
        save(&channels[1], niches[0], VideoFormat::Long, 500);
        let second = channels[1].id;

        let bardo = cx.new(|_| bardo);
        let shown = bardo.clone();
        let (screen, cx) = cx.add_window_view(|window, cx| ResearchScreen::new(shown, window, cx));
        let themes = cx.update(|window, cx| cx.new(|cx| ThemesScreen::new(bardo, window, cx)));
        let asked = Rc::new(RefCell::new(None));
        let heard = Rc::clone(&asked);
        let _asked = cx.update(|_, cx| {
            cx.subscribe(&screen, move |_, event: &OpenNicheIdeas, _| {
                *heard.borrow_mut() = Some((event.channel, event.niche.clone(), event.format));
            })
        });
        cx.simulate_resize(gpui_kit::size(kit::fixed(1000.), kit::fixed(1600.)));
        screen.update_in(cx, |screen, window, cx| screen.select(second, window, cx));
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        // The panel says which uploads were read, and no card again (#975).
        assert!(cx.debug_bounds("niche-measured").is_none());
        let button = cx.debug_bounds("niche-ideas-1").expect("on screen");
        // Its row is as wide as the card; the button starts it.
        let on_it = gpui_kit::point(button.left() + kit::fixed(12.), button.center().y);
        cx.simulate_click(on_it, Modifiers::default());
        let (channel, niche, format) = asked.borrow_mut().take().expect("asked for");
        assert_eq!((channel, niche.label()), (second, "deep sea"));
        assert_eq!(format, VideoFormat::Short);

        themes.update_in(cx, |themes, window, cx| {
            themes.show_niche(channel, &niche, format, window, cx);
            assert_eq!(themes.shown(cx), (Some(second), Some("deep sea".into())));
            assert_eq!(themes.format(), Some(VideoFormat::Short));
            // The long results on screen open the long videos' ideas.
            let first = Niche::new("space history").unwrap();
            themes.show_niche(channel, &first, VideoFormat::Long, window, cx);
            assert_eq!(themes.format(), Some(VideoFormat::Long));
        });

        screen.update(cx, |screen, cx| {
            let measured = |screen: &ResearchScreen| {
                let rows = &screen.view.as_ref().unwrap().rows;
                rows.iter()
                    .map(|row| row.result.as_ref().and_then(|result| result.format))
                    .collect::<Vec<_>>()
            };
            let (short, long) = (Some(VideoFormat::Short), Some(VideoFormat::Long));
            assert_eq!(measured(screen), [short, short]);
            screen.pick_format(VideoFormat::Long, cx);
            assert_eq!(measured(screen), [long, None]);
            screen.pick_format(VideoFormat::Short, cx);
            assert_eq!(screen.other_format, None, "it follows the channel again");
        });
        // The way back from Themes: that channel, in the format asked for.
        screen.update_in(cx, |screen, window, cx| {
            screen.show_format(channels[0].id, VideoFormat::Long, window, cx);
            assert_eq!(screen.selected, Some(channels[0].id));
            assert_eq!(screen.other_format, Some(VideoFormat::Long));
        });
    }
}
