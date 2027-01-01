//! The video list (#400): every video of the open project (or the loose
//! videos) as a table with a miniature per row, where the Videos screen
//! starts and where the way back from a video leads. The rows show at
//! once, each as tall as it will be; each video's stages are read after,
//! one video at a time, and its miniature is made in the background.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use bardo_app::bardo_domain::{ChannelId, VideoProjectId};
use bardo_app::{
    Control, Destination, NextStep, Stage, Text, TourAnchor, VideoListed, VideoProgress,
};
use gpui_kit::component::{IconName, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, ClickEvent, ScrollHandle, SharedString, Task, Window};

use super::{ProjectsScreen, StartVideo};
use crate::kit::{self, Tone};
use crate::layout;
use crate::miniatures::MiniatureLoader;
use crate::parts::{
    Action, Fact, Header, More, OnClick, PageRoom, ScreenParts, StageLine, VideoTable, VideoTile,
};
use crate::shell::tr;

/// The pause between two videos whose stages are read: reading one is
/// costly, so the window answers in between.
const BETWEEN_VIDEOS: Duration = Duration::from_millis(4);

/// The Videos screen as a list of videos.
pub(super) struct VideoList {
    /// Whether the list is on screen, in place of the open video.
    pub(super) shown: bool,
    videos: Vec<VideoListed>,
    /// Where each video stands, as read so far; `None` for one whose
    /// stages could not be read.
    progress: HashMap<VideoProjectId, Option<VideoProgress>>,
    failed: bool,
    /// What it shows may have changed: read again when it is next drawn,
    /// so a list that is not on screen reads nothing.
    stale: bool,
    miniatures: MiniatureLoader,
    /// The one channel whose videos it shows (#901); `None` for them all.
    channel: Option<ChannelId>,
    /// The videos' stages being read, one at a time.
    reading: Option<Task<()>>,
    scroll: ScrollHandle,
}

impl VideoList {
    /// The list a new screen starts on.
    pub(super) fn new() -> Self {
        Self {
            shown: true,
            videos: Vec::new(),
            progress: HashMap::new(),
            failed: false,
            stale: true,
            miniatures: MiniatureLoader::default(),
            channel: None,
            reading: None,
            scroll: ScrollHandle::new(),
        }
    }
}

impl ProjectsScreen {
    /// Whether the list of videos is on screen, in place of a video.
    pub fn lists_videos(&self) -> bool {
        self.list.shown
    }

    /// Shows the list of videos: where the navigation's entry picked
    /// again and the way back from a video lead.
    pub fn show_list(&mut self, cx: &mut Context<Self>) {
        self.bardo
            .update(cx, |bardo, _| bardo.close_video_settings());
        self.list.shown = true;
        // *Move to a project* is the open video's.
        self.move_form = None;
        self.load_list(cx);
        cx.notify();
    }

    /// Leaves the list for the video open under it.
    pub fn leave_list(&mut self, cx: &mut Context<Self>) {
        if self.list.shown {
            // *New loose video* and *New ad…* are the list's (#698); the
            // first waits there with what was typed (#1007).
            self.put_loose_form_away(cx);
            self.new_ad = None;
            self.list.shown = false;
            self.list.reading = None;
            cx.notify();
        }
    }

    /// Brings what is over the list into view.
    pub(super) fn show_list_top(&self) {
        self.list.scroll.set_offset(gpui_kit::Point::default());
    }

    /// Another project opened: its videos, from the list.
    pub(super) fn list_another_project(&mut self) {
        self.list = VideoList::new();
    }

    /// What the list shows may have changed elsewhere: it is read again
    /// the next time it is drawn.
    pub(super) fn load_list(&mut self, cx: &mut Context<Self>) {
        self.list.stale = true;
        if self.list.shown {
            cx.notify();
        }
    }

    /// Reads the list: the rows at once, then each video's stages.
    fn read_list(&mut self, cx: &mut Context<Self>) {
        self.list.stale = false;
        let listed = self.bardo.read(cx).video_list(self.show_archived);
        self.list.failed = listed.is_err();
        self.list.videos = listed.unwrap_or_default();
        // What is published says so by itself: no stage of it waits.
        let listed: Vec<VideoProjectId> = self
            .list
            .videos
            .iter()
            .filter(|video| video.posted.is_none())
            .map(|video| video.id)
            .collect();
        self.list.progress.retain(|id, _| listed.contains(id));
        // A channel whose last video left the list filters nothing.
        if !self
            .list_channels()
            .iter()
            .any(|(id, _)| Some(*id) == self.list.channel)
        {
            self.list.channel = None;
        }
        let pictures: Vec<_> = self
            .list
            .videos
            .iter()
            .filter_map(|video| video.picture.clone())
            .collect();
        let bardo = self.bardo.clone();
        self.list.miniatures.want(
            pictures,
            &bardo,
            |this: &mut Self| &mut this.list.miniatures,
            cx,
        );
        // Each video's stages, from the top: what was read before keeps
        // showing until it is read again.
        self.list.reading = Some(cx.spawn(async move |this, cx| {
            for video in listed {
                let read = this.update(cx, |this, cx| {
                    let progress = this.bardo.read(cx).video_progress(video);
                    this.list.progress.insert(video, progress);
                    cx.notify();
                });
                if read.is_err() {
                    return;
                }
                cx.background_executor().timer(BETWEEN_VIDEOS).await;
            }
        }));
    }

    /// Whether `video` is listed apart, as published. The archived ones
    /// are one list, whatever became of them.
    fn apart(&self, video: &VideoListed) -> bool {
        video.posted.is_some() && !self.show_archived
    }

    /// The channels the listed videos are of, each once, by name.
    fn list_channels(&self) -> Vec<(ChannelId, SharedString)> {
        let mut channels: Vec<(ChannelId, SharedString)> = Vec::new();
        for video in &self.list.videos {
            if let (Some(id), Some(name)) = (video.channel, &video.channel_name)
                && !channels.iter().any(|(listed, _)| *listed == id)
            {
                channels.push((id, SharedString::from(name.clone())));
            }
        }
        channels.sort_by_key(|(_, name)| name.to_lowercase());
        channels
    }

    /// The choice of the channel whose videos show, once the list has
    /// videos of more than one.
    fn channel_filter(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let channels = self.list_channels();
        if channels.len() < 2 {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let picked = self
            .list
            .channel
            .and_then(|channel| channels.iter().position(|(id, _)| *id == channel))
            .map_or(0, |ix| ix + 1);
        let names = std::iter::once(tr(bardo, Text::VideoListEveryChannel))
            .chain(channels.iter().map(|(_, name)| name.clone()));
        let ids: Vec<ChannelId> = channels.iter().map(|(id, _)| *id).collect();
        Some(
            kit::choices(
                "video-list-channel",
                names,
                Some(picked),
                cx.listener(move |this, ix: &usize, _, cx| {
                    this.list.channel = ix.checked_sub(1).and_then(|ix| ids.get(ix)).copied();
                    this.list.scroll.set_offset(Default::default());
                    cx.notify();
                }),
                cx,
            )
            .into_any_element(),
        )
    }

    /// Opens `video` from the list, at `stage` (`None`: where it was
    /// left; Edit opens the editor).
    fn open_listed(
        &mut self,
        video: VideoProjectId,
        stage: Option<Stage>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave_list(cx);
        self.show_project(video, window, cx);
        if self.project != Some(video) {
            // It is gone since the list was read.
            self.show_list(cx);
            return;
        }
        if let Some(stage) = stage {
            self.show_stage(stage, window, cx);
        }
    }

    fn opens(video: VideoProjectId, stage: Option<Stage>, cx: &mut Context<Self>) -> OnClick {
        Rc::new(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.open_listed(video, stage, window, cx);
        }))
    }

    /// A listed video as a row of the table.
    fn listed_tile(&self, ix: usize, video: &VideoListed, cx: &mut Context<Self>) -> VideoTile {
        let progress = self.list.progress.get(&video.id).and_then(Option::as_ref);
        let stage = progress.and_then(|progress| progress.next.stage());
        let step = Self::opens(video.id, stage, cx);
        let open = Self::opens(video.id, None, cx);
        let bardo = self.bardo.read(cx);
        let mut facts = Vec::new();
        if let Some(channel) = &video.channel_name {
            facts.push(Fact::new(channel.clone()));
        }
        // Every one of them is of the channel picked over the list.
        if self.list.channel.is_some() {
            facts.clear();
        }
        // A highlight is as long as what was cut, which no format says.
        let posted = video.posted.filter(|_| self.apart(video));
        // A published one says its day and its views instead.
        if !video.is_highlight && posted.is_none() {
            facts.push(Fact::new(tr(bardo, Text::VideoFormatBrief(video.format))));
        }
        let standing = match video.posted {
            Some(posted) => Some(bardo.posted_standing(posted.at)),
            None => progress.map(|progress| bardo.video_standing(progress)),
        };
        let mut numbers = posted
            .map(|posted| bardo.posted_facts(posted))
            .unwrap_or_default()
            .into_iter()
            .map(SharedString::from);
        let (day, views) = (numbers.next(), numbers.next());
        let chip = |tone, text| kit::chip(tone, tr(bardo, text), cx).into_any_element();
        let mut chips = Vec::new();
        if video.is_ad {
            chips.push(chip(Tone::Info, Text::ProjectAd));
        }
        if video.is_highlight {
            chips.push(chip(Tone::Info, Text::OverviewHighlight));
        }
        if video.is_concept {
            chips.push(chip(Tone::Info, Text::ConceptBadge));
        }
        if self.show_archived {
            chips.push(chip(Tone::Neutral, Text::ArchivedTag));
        }
        let to_do = progress.is_some_and(|progress| matches!(progress.next, NextStep::Do(_)));
        let price = progress.and_then(|progress| {
            let whole = bardo.next_step_estimate(&progress.next)?;
            let brief = bardo.next_step_estimate_brief(&progress.next)?;
            Some((whole, brief))
        });
        let action = Action::new(
            ("video-list-open", ix),
            tr(
                bardo,
                if to_do {
                    Text::OverviewContinue
                } else {
                    Text::OverviewOpen
                },
            ),
            kit::Rank::Quiet,
            step,
        )
        .estimate(price.as_ref().map(|(_, brief)| brief.clone().into()));
        // Its drafts and their finals, in words.
        let action = match price {
            Some((whole, brief)) if whole != brief => action.tip(whole),
            _ => action,
        };
        let said = |part: fn(&bardo_app::VideoStanding) -> Option<String>| {
            standing.as_ref().and_then(part).map(SharedString::from)
        };
        VideoTile {
            id: ("video-list-row", ix).into(),
            miniature: self
                .list
                .miniatures
                .miniature(video.picture.as_ref(), video.format)
                .titled(&video.title),
            title: SharedString::from(video.title.clone()),
            facts,
            chips,
            // A posted video shows no line of stages: none of them waits.
            stages: progress
                .filter(|_| standing.as_ref().is_some_and(|standing| standing.line))
                .map(|progress| StageLine::new(bardo, &progress.stages, progress.next.stage())),
            state: day.or_else(|| said(|standing| standing.state.clone())),
            since: views.or_else(|| said(|standing| standing.since.clone())),
            waiting: said(|standing| standing.waiting.clone()),
            step: said(|standing| standing.step.clone()),
            next: Some(action),
            on_click: open,
            posted: video.posted.is_some(),
        }
    }

    /// The header over the list: the screen's title, what the list is in
    /// its help, *Show archived* behind the *more* menu, and *New video*,
    /// which goes to where a video starts (#901); with no project open,
    /// *New loose video* and *New ad…*.
    fn list_header(&self, cx: &mut Context<Self>) -> Header {
        let archived_item = self.archived_item(cx);
        let bardo = self.bardo.read(cx);
        let mut header = Header::place(bardo, Destination::Videos, cx);
        if self.loose {
            header.title = tr(bardo, Text::LooseTitle).into_any_element();
            header.help.explain(tr(bardo, Text::LooseHint), None);
        }
        header.help.explain(tr(bardo, Text::VideoListHint), None);
        header.more = Some(More {
            back: Some(Rc::clone(&self.removal_back)),
            id: "video-more".into(),
            name: tr(bardo, Text::VideoMoreActions),
            items: vec![archived_item],
        });
        if !self.loose {
            let channel = self.list.channel;
            header.actions.push(
                Action::on(
                    "video-new",
                    tr(bardo, Text::VideoListNew),
                    // An empty list has its own way there.
                    kit::lead_if(!self.list.videos.is_empty(), kit::Lead::Create),
                    cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(StartVideo { channel })),
                )
                .tip(tr(bardo, Text::VideoListNewHint))
                .anchor(TourAnchor::Control(Control::NewVideo)),
            );
        }
        self.loose_actions(&mut header, cx);
        header
    }

    /// The Videos screen as the list of videos.
    pub(super) fn list_screen(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.list.stale {
            self.read_list(cx);
        }
        let mut parts = ScreenParts::new(self.list_header(cx));
        parts.scroll = Some(self.list.scroll.clone());
        if let Some(card) = self.loose_card(window, cx) {
            parts.notices.push(card);
        }
        // A collection of cards from 1600 px.
        parts.room = PageRoom::Filled;
        parts.toolbar = self.channel_filter(cx);
        let videos = self.list.videos.clone();
        let (published, going): (Vec<_>, Vec<_>) = videos
            .iter()
            .enumerate()
            .filter(|(_, video)| self.list.channel.is_none() || video.channel == self.list.channel)
            .partition(|(_, video)| self.apart(video));
        let mut tiles = |videos: Vec<(usize, &VideoListed)>| -> Vec<VideoTile> {
            videos
                .into_iter()
                .map(|(ix, video)| self.listed_tile(ix, video, cx))
                .collect()
        };
        let (published, going) = (tiles(published), tiles(going));
        let bardo = self.bardo.read(cx);
        if self.list.failed {
            parts.notices.push(
                kit::notice(Tone::Danger, tr(bardo, Text::ProjectsNotLoaded), cx)
                    .into_any_element(),
            );
        } else if videos.is_empty() {
            parts.room = PageRoom::Measured;
            parts.content.push(self.no_videos(cx));
        } else {
            let heading = |text: Text, n: usize| {
                kit::section_heading(SharedString::from(
                    bardo.text_with(text, &[("n", &n.to_string())]),
                ))
                .into_any_element()
            };
            // One list has no heading: the screen's title names it.
            let apart = !published.is_empty();
            let mut sections = Vec::new();
            if !going.is_empty() {
                let heading = apart.then(|| heading(Text::VideoListInProgress, going.len()));
                let table = VideoTable {
                    id: "video-list".into(),
                    headings: [
                        tr(bardo, Text::VideoTableVideo),
                        tr(bardo, Text::VideoTableStage),
                        tr(bardo, Text::VideoTableNext),
                    ],
                    tiles: going,
                    steady: true,
                };
                sections.push((heading, layout::video_table(table, window, cx)));
            }
            if apart {
                sections.push((
                    Some(heading(Text::VideoListPublished, published.len())),
                    layout::published_videos("video-list-published", published, cx),
                ));
            }
            let sections = sections.into_iter().enumerate();
            parts.content.extend(sections.map(|(ix, (heading, list))| {
                let section = v_flex().w_full().gap_2().children(heading).child(list);
                if ix > 0 {
                    return section.into_any_element();
                }
                kit::anchor_in(
                    TourAnchor::Control(Control::ListedVideos),
                    section,
                    Some(&self.list.scroll),
                )
                .w_full()
                .into_any_element()
            }));
        }
        layout::screen(parts, cx)
    }

    /// The way back to the list, in a video's header: an arrow alone in
    /// every window, since words there are room the video's title needs
    /// (#660, #900). Its tooltip says where it leads.
    pub(super) fn list_link(&self, cx: &mut Context<Self>) -> AnyElement {
        let back = cx.listener(|this, _: &ClickEvent, _, cx| this.show_list(cx));
        kit::anchor(
            TourAnchor::Control(Control::VideoList),
            kit::icon_line_start(
                kit::icon_button(
                    "videos-back",
                    IconName::ChevronLeft,
                    tr(self.bardo.read(cx), Text::VideoListAll),
                    kit::Rank::Quiet,
                )
                .on_click(back),
            ),
        )
        .into_any_element()
    }
}

#[cfg(test)]
impl ProjectsScreen {
    pub(crate) fn bardo_for_tests(&self) -> gpui_kit::Entity<bardo_app::Bardo> {
        self.bardo.clone()
    }

    /// The list as it opens: its rows, and no stage read.
    pub(crate) fn list_unread_for_tests(&mut self, cx: &mut Context<Self>) {
        self.list = VideoList::new();
        cx.notify();
    }

    /// How many of the listed videos wait for their stages.
    pub(crate) fn stages_to_read_for_tests(&self) -> usize {
        (self.list.videos.iter())
            .filter(|video| video.posted.is_none())
            .filter(|video| !self.list.progress.contains_key(&video.id))
            .count()
    }

    /// Puts `progress` in place of what would be read of each video.
    pub(crate) fn read_for_tests(
        &mut self,
        progress: impl Fn(VideoProjectId) -> Option<VideoProgress>,
        cx: &mut Context<Self>,
    ) {
        self.list.reading = None;
        let going = self
            .list
            .videos
            .iter()
            .filter(|video| video.posted.is_none());
        self.list.progress = going.map(|video| (video.id, progress(video.id))).collect();
        cx.notify();
    }
}
