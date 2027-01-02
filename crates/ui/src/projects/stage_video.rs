//! What plays on Render, Publish and Highlight (#905): the cut as it is
//! now in the shape of the network picked, or the rendered file; and on
//! Capture (#972), the recording its takes are cut from. One player serves
//! them all. At rest it shows one picture and runs nothing;
//! off those stages, and off the screen, it is freed with its picture.
//! What is played, and from what, lives in `bardo_app`.

use std::rc::Rc;
use std::time::Duration;

use bardo_app::bardo_domain::{AspectRatio, Capture, NetworkAccountId, VideoProjectId};
use bardo_app::{Bardo, Control, Film, FilmOf, Stage, StageVideo, Text, TourAnchor, Wave};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, ImageSource, ObjectFit, SharedString, Task, Window, div, img,
};

use super::{EditorAt, OpenEditor, ProjectsScreen};
use crate::highlights::Player;
use crate::kit::TextRoles as _;
use crate::kit::{self, Heard, Mark, PlayerAct, Tone};
use crate::layout;
use crate::shell::tr;

/// The least and the most a picture is high, in px at 100%.
const LEAST: f32 = 180.;
const MOST: f32 = 540.;
/// How much of the window's height a recording's picture takes, and the
/// least and the most it is high: the takes under it are what the stage is for.
const RECORDING: f32 = 0.2;
const LEAST_RECORDING: f32 = 140.;
const MOST_RECORDING: f32 = 240.;
/// The narrowest a player is: under an upright picture the wave still has
/// room to be gone through by.
const NARROWEST: f32 = 280.;
/// The narrowest what stands beside a player gets, before it goes under.
pub(super) const FACTS: f32 = 220.;

/// What the player is for: another one of these is another thing to play.
/// The last number counts the times the video was read.
type Asked = (VideoProjectId, Stage, Option<NetworkAccountId>, u64);

/// See the module.
#[derive(Default)]
pub(super) struct StagePlayer {
    /// What `shown` answers.
    asked: Option<Asked>,
    pub(super) shown: Option<StageVideo>,
    pub(super) player: Option<Player>,
    wave: Option<Rc<Wave>>,
    /// How many of the sounds the wave was made from, or tried.
    wave_of: usize,
    wave_making: Option<Task<()>>,
    /// How often the video was read: it may have changed each time.
    reads: u64,
    /// Where a video was left, to go on from there.
    left: Option<(VideoProjectId, Duration)>,
}

impl StagePlayer {
    /// The video was read again.
    pub(super) fn read_again(&mut self) {
        self.reads += 1;
    }

    pub(super) fn film(&self) -> Option<&Film> {
        match &self.shown {
            Some(StageVideo::Film(film)) => Some(film),
            _ => None,
        }
    }

    pub(super) fn is_playing(&self) -> bool {
        (self.player.as_ref()).is_some_and(|player| player.player.is_playing())
    }

    pub(super) fn pause(&mut self) {
        if let Some(player) = self.player.as_mut() {
            player.player.stop();
        }
    }

    pub(super) fn position(&self) -> Duration {
        (self.player.as_ref()).map_or(Duration::ZERO, |player| player.player.position())
    }

    /// Stops what plays, where it is.
    pub(super) fn stop(&mut self) {
        if let Some(player) = self.player.as_mut() {
            player.player.stop();
        }
    }

    /// Frees the player, its picture and its wave.
    fn free_player(&mut self, window: &mut Window, cx: &mut App) {
        if let Some(player) = self.player.take() {
            if let Some((project, ..)) = self.asked {
                self.left = Some((project, player.player.position()));
            }
            player.free(window, cx);
        }
        self.wave = None;
        self.wave_of = 0;
        self.wave_making = None;
    }
}

/// How large a picture of `aspect` is drawn on `stage`, in px at 100%: with
/// what stands over it there, its button and its wave stay in the window,
/// and a wide one leaves room beside it for what is said of it.
fn picture_size(stage: Stage, aspect: AspectRatio, window_height: f32) -> (f32, f32) {
    let (across, down) = aspect.ratio();
    let share = match (stage, aspect) {
        (Stage::Highlight, _) => 0.5,
        (_, AspectRatio::Landscape) => 0.27,
        (Stage::Publish, AspectRatio::Vertical) => 0.46,
        (_, AspectRatio::Vertical) => 0.37,
    };
    let height = (window_height * share).clamp(LEAST, MOST);
    (height * across as f32 / down as f32, height)
}

/// `player` with `texts` beside it, no narrower than `least`, or over them
/// where there is no room for both.
pub(super) fn beside(
    player: Option<AnyElement>,
    least: f32,
    texts: impl IntoIterator<Item = AnyElement>,
) -> AnyElement {
    let texts = v_flex().gap_4().children(texts);
    match player {
        None => texts.w_full().into_any_element(),
        Some(player) => h_flex()
            .w_full()
            .flex_wrap()
            .items_start()
            .gap_x_6()
            .gap_y_4()
            .child(player)
            .child(
                texts
                    // As wide as the row where it is narrower than `least`.
                    .flex_1()
                    .flex_basis(kit::scaled(least))
                    .min_w_0()
                    .debug_selector(|| "stage-video-texts".into()),
            )
            .into_any_element(),
    }
}

impl ProjectsScreen {
    /// Frees what the stages play, when the screen is not the one shown.
    pub(crate) fn rest_stage_video(&mut self, window: &mut Window, cx: &mut App) {
        self.stage_player.free_player(window, cx);
        self.stage_player.asked = None;
        self.stage_player.shown = None;
    }

    /// The network whose video `stage` plays, where it has one.
    fn stage_video_account(&self, stage: Stage) -> Option<NetworkAccountId> {
        match stage {
            Stage::Render => (self.render_review.as_ref())
                .and_then(|review| Some(self.shown_target(review)?.account)),
            Stage::Publish => {
                (self.export_view.as_ref()).and_then(|view| Some(self.shown_network(view)?.account))
            }
            _ => None,
        }
    }

    /// What `stage` plays, as things are now.
    fn read_stage_video(
        &self,
        project: VideoProjectId,
        stage: Stage,
        cx: &App,
    ) -> Option<StageVideo> {
        let bardo = self.bardo.read(cx);
        let read = match stage {
            Stage::Render => {
                let review = self.render_review.as_ref()?;
                bardo.target_video(review, self.shown_target(review)?)
            }
            Stage::Publish => {
                let target = self.shown_network(self.export_view.as_ref()?)?;
                Ok(bardo.file_video(target.render.as_ref()?))
            }
            // The stage says itself how far an uncut one got.
            Stage::Highlight => {
                let ready = |stage: &bardo_app::HighlightStage| {
                    stage.making == bardo_app::MakingState::Ready
                };
                self.highlight.as_ref().filter(|stage| ready(stage))?;
                bardo.cut_video(project)
            }
            Stage::Capture => bardo
                .recording_video(self.capture_shown()?)
                .map_err(Into::into),
            _ => return None,
        };
        read.inspect_err(|error| tracing::warn!("a stage has no video to play: {error}"))
            .ok()
    }

    /// Makes the player fit the stage on screen, and moves it on.
    pub(super) fn follow_stage_video(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let nothing_open = self.list.shown || (self.channels.is_empty() && !self.loose);
        let stage = (!nothing_open)
            .then(|| self.current_stage())
            .flatten()
            .filter(|stage| {
                matches!(
                    stage,
                    Stage::Capture | Stage::Render | Stage::Publish | Stage::Highlight
                )
            });
        let Some((project, stage)) = self.project.zip(stage) else {
            return self.rest_stage_video(window, cx);
        };
        let asked = (
            project,
            stage,
            self.stage_video_account(stage),
            self.stage_player.reads,
        );
        if self.stage_player.asked != Some(asked) {
            let shown = self.read_stage_video(project, stage, cx);
            self.show_stage_video(asked, shown, window, cx);
        }
        if let Some(player) = self.stage_player.player.as_mut()
            && player.player.needs_ticks()
        {
            player.advance(window, cx);
            window.request_animation_frame();
        }
    }

    fn show_stage_video(
        &mut self,
        asked: Asked,
        shown: Option<StageVideo>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let film = match &shown {
            Some(StageVideo::Film(film)) => Some(film.clone()),
            _ => None,
        };
        let state = &mut self.stage_player;
        let same = film.is_some() && state.player.is_some() && film.as_deref() == state.film();
        let same_stage = (state.asked)
            .is_some_and(|(project, stage, ..)| (project, stage) == (asked.0, asked.1));
        // Render and Publish show the same file: it stops between them too.
        if same && !same_stage {
            state.stop();
        }
        if !same {
            // Another network's shape of the same video goes on from where
            // this one is, and plays on while the stage is the same.
            let plays_on = state.is_playing() && same_stage;
            state.free_player(window, cx);
            if let Some(film) = &film {
                let mut player = self.bardo.read(cx).film_player(film);
                let at = state
                    .left
                    .filter(|(project, at)| *project == asked.0 && *at < film.duration)
                    .map_or(Duration::ZERO, |(_, at)| at);
                if plays_on {
                    player.play_from(at);
                } else {
                    player.go(at);
                }
                state.player = Some(Player::new(player));
            }
        }
        state.asked = Some(asked);
        state.shown = shown;
        self.want_stage_wave(false, cx);
    }

    /// Gets the wave of what is played, once there is one to get, and again
    /// when more of its sounds have theirs. `make`:
    /// also when it takes reading the whole file.
    fn want_stage_wave(&mut self, make: bool, cx: &mut Context<Self>) {
        let state = &self.stage_player;
        let Some(film) = state.film() else {
            return;
        };
        let Some((maker, sounds)) = self.bardo.read(cx).film_wave(film, make) else {
            return;
        };
        // The peaks of the cut's sounds come one by one.
        if sounds <= state.wave_of {
            return;
        }
        self.stage_player.wave_of = sounds;
        // Another film drops this with its task.
        self.stage_player.wave_making = Some(cx.spawn(async move |this, cx| {
            let made = cx.background_executor().spawn(async { maker.run() }).await;
            let _ = this.update(cx, |this, cx| match made {
                Ok(wave) => {
                    this.stage_player.wave = Some(Rc::new(wave));
                    cx.notify();
                }
                // The line goes on working in its place.
                Err(error) => tracing::warn!("a video's wave was not made: {error}"),
            });
        }));
    }

    /// Opens the editor at the moment the stage's player is at.
    pub(super) fn open_edit(&mut self, cx: &mut Context<Self>) {
        let Some(project) = self.project else {
            return;
        };
        self.pause_control();
        cx.emit(OpenEditor {
            project,
            at: match self.stage_player.player {
                Some(_) => EditorAt::Moment(self.stage_player.position()),
                None => EditorAt::Cut,
            },
        });
    }

    /// The capture whose recording the Capture stage plays.
    fn capture_shown(&self) -> Option<&Capture> {
        self.narration.as_ref()?.capture.as_ref()
    }

    pub(super) fn act_on_stage_video(&mut self, act: PlayerAct, cx: &mut Context<Self>) {
        let playing = self.stage_player.is_playing();
        let Some(player) = self.stage_player.player.as_mut() else {
            return;
        };
        match act {
            PlayerAct::Toggle if playing => player.player.stop(),
            PlayerAct::Toggle => {
                player.player.resume();
                // A take's video on the same stage: one at a time.
                self.pause_control();
                self.want_stage_wave(true, cx);
            }
            PlayerAct::Go(at) => player.player.go(at),
            // Only the Capture stage's has marks: its takes.
            PlayerAct::Mark(take) => return self.go_to_take(take, cx),
        }
        cx.notify();
    }

    /// The player of the stage on screen; `None` where it has nothing to
    /// play. `shape` is what stands in for a video that is not there yet,
    /// and `beside_title` goes with its title.
    pub(super) fn stage_video(
        &self,
        shape: AspectRatio,
        beside_title: Option<AnyElement>,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let state = &self.stage_player;
        let shown = state.shown.as_ref()?;
        let bardo = self.bardo.read(cx);
        let (of, aspect) = match shown {
            StageVideo::Film(film) => (film.of, film.aspect),
            StageVideo::Preparing { .. } | StageVideo::AfterRender | StageVideo::Stopped => {
                (FilmOf::Cut, shape)
            }
            StageVideo::Rendering | StageVideo::FileGone => (FilmOf::File, shape),
            StageVideo::RecordingGone => (FilmOf::Recording, shape),
        };
        let title = tr(
            bardo,
            match of {
                FilmOf::Cut => Text::StageVideoCut,
                FilmOf::File => Text::StageVideoFile,
                FilmOf::Recording => Text::StageVideoRecording,
            },
        );
        let (_, stage, ..) = state.asked?;
        let height = layout::room(cx).height;
        let (width, _) = match layout::inspector_lies_over(cx) {
            // At the top of its page, over a foot, instead of in a pane.
            true if stage == Stage::Highlight => picture_size(Stage::Render, aspect, height),
            _ => picture_size(stage, aspect, height),
        };
        let (across, down) = aspect.ratio();
        let screen = div()
            .relative()
            .flex_none()
            .w(kit::scaled(width))
            .max_w_full()
            .aspect_ratio(across as f32 / down as f32)
            .rounded_md()
            .overflow_hidden()
            .debug_selector(|| "stage-video".into());
        let body = match shown {
            StageVideo::Film(film) => self.stage_film(film, title.clone(), screen, cx),
            other => {
                let t = &crate::appearance::look(cx).tokens;
                let place = screen
                    .bg(t.sunken)
                    .border(t.border_width)
                    .border_color(t.border)
                    .child(waiting(bardo, other, cx));
                (h_flex().w_full().justify_center().child(place)).into_any_element()
            }
        };
        let head = h_flex()
            .w_full()
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(div().min_w_0().text_caption().font_semibold().child(title))
            .children(beside_title);
        let again = self.get_ready_button(cx);
        // A highlight's cut has that button in its card (#975).
        let open = (stage != Stage::Highlight).then(|| {
            kit::line_start_if(
                again.is_none(),
                kit::button(
                    "stage-video-edit",
                    tr(bardo, Text::StageVideoOpenEdit),
                    kit::Rank::Quiet,
                )
                .debug_selector(|| "stage-video-edit".into())
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_edit(cx))),
            )
        });
        let under = (again.is_some() || open.is_some()).then(|| {
            h_flex()
                .w_full()
                .flex_wrap()
                .gap_2()
                .children(again)
                .children(open)
        });
        let (anchor, scroll) = match stage {
            Stage::Render => (
                TourAnchor::Control(Control::RenderVideo),
                Some(&self.inspector_scroll),
            ),
            Stage::Publish => (
                TourAnchor::Control(Control::PublishVideo),
                Some(&self.publish_scroll),
            ),
            _ => (
                TourAnchor::Control(Control::HighlightVideo),
                Some(&self.page_scroll),
            ),
        };
        let column = v_flex()
            .w_full()
            .gap_2()
            .child(head)
            .child(body)
            .children(under);
        // The width is said by what lies in the row: a share of the row's own
        // says nothing further in.
        Some(
            kit::anchor_in(anchor, column, scroll)
                .flex_none()
                .w(kit::scaled(width.max(NARROWEST)))
                .max_w_full()
                .into_any_element(),
        )
    }

    /// What makes a video whose making was stopped ready to play.
    fn get_ready_button(&self, cx: &Context<Self>) -> Option<Div> {
        let (project, stage, ..) = self.stage_player.asked?;
        (self.stage_player.shown == Some(StageVideo::Stopped)).then(|| {
            h_flex().child(
                kit::button(
                    "stage-video-get-ready",
                    tr(self.bardo.read(cx), Text::StageVideoGetReady),
                    kit::Rank::Secondary,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let bardo = this.bardo.read(cx);
                    let started = match (stage, this.capture_shown()) {
                        (Stage::Capture, Some(capture)) => {
                            bardo.get_recording_ready(capture).map_err(Into::into)
                        }
                        _ => bardo.get_cut_ready(project),
                    };
                    if let Err(error) = started {
                        tracing::warn!("a stage's video cannot be got ready: {error}");
                    }
                    this.stage_player.read_again();
                    cx.notify();
                })),
            )
        })
    }

    /// The Capture stage's player (#972): the recording's picture, and
    /// beside it what it is gone through by, with `marks` on its wave. The
    /// picture is low, so that the takes come into view under it.
    pub(super) fn recording_player(
        &self,
        capture: &Capture,
        marks: Vec<Mark>,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let shown = self.stage_player.shown.as_ref()?;
        let bardo = self.bardo.read(cx);
        let (across, down) = (capture.video.width.max(1), capture.video.height.max(1));
        let ratio = across as f32 / down as f32;
        let height = (layout::room(cx).height * RECORDING).clamp(LEAST_RECORDING, MOST_RECORDING);
        let screen = div()
            .relative()
            .flex_none()
            .w(kit::scaled(height * ratio))
            .max_w_full()
            .aspect_ratio(ratio)
            .rounded_md()
            .overflow_hidden()
            .debug_selector(|| "stage-video".into());
        let title = tr(bardo, Text::StageVideoRecording);
        let head = div().text_caption().font_semibold().child(title.clone());
        let beside = v_flex()
            .flex_1()
            .min_w(kit::scaled(NARROWEST))
            .gap_2()
            .child(head);
        let row = h_flex().w_full().flex_wrap().items_center().gap_4();
        Some(
            match shown {
                StageVideo::Film(film) => {
                    let (player, says) = self.film_player(film, title, cx);
                    row.child(self.film_picture(film, screen, cx))
                        .child(beside.child(player.marks(marks)).children(says))
                }
                // Said where there is room for it: an upright picture is narrow.
                other => {
                    let t = &crate::appearance::look(cx).tokens;
                    let place = screen
                        .bg(t.sunken)
                        .border(t.border_width)
                        .border_color(t.border);
                    let (says, works) = match other {
                        StageVideo::Preparing { .. } => {
                            (tr(bardo, Text::StageVideoRecordingPreparing), true)
                        }
                        other => said_of(bardo, other),
                    };
                    let says = match other {
                        StageVideo::RecordingGone => {
                            kit::notice(Tone::Warning, says, cx).into_any_element()
                        }
                        _ => h_flex()
                            .gap_2()
                            .items_center()
                            .when(works, |line| line.child(Spinner::new().small()))
                            .child(div().min_w_0().text_body().text_color(t.text2).child(says))
                            .into_any_element(),
                    };
                    // Where a recording is imported.
                    let again = (*other == StageVideo::RecordingGone).then(|| {
                        h_flex().child(
                            kit::button(
                                "recording-gone-narration",
                                tr(bardo, Text::ScenesOpenNarration),
                                kit::Rank::Secondary,
                            )
                            .debug_selector(|| "recording-gone-narration".into())
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| this.pick_stage(Stage::Narration, cx),
                            )),
                        )
                    });
                    row.child(place).child(
                        beside
                            .child(says)
                            .children(self.get_ready_button(cx))
                            .children(again),
                    )
                }
            }
            .into_any_element(),
        )
    }

    /// The picture, what it is gone through by, and what went wrong.
    fn stage_film(
        &self,
        film: &Film,
        name: SharedString,
        screen: Div,
        cx: &Context<Self>,
    ) -> AnyElement {
        let (player, says) = self.film_player(film, name, cx);
        let picture = self.film_picture(film, screen, cx);
        v_flex()
            .w_full()
            .gap_2()
            .child(player.child(h_flex().w_full().justify_center().child(picture)))
            .children(says)
            .into_any_element()
    }

    /// The moment `film` is at, in `screen`.
    fn film_picture(&self, film: &Film, screen: Div, cx: &Context<Self>) -> Div {
        let state = &self.stage_player;
        let bardo = self.bardo.read(cx);
        let at = state.position();
        let frame = (state.player.as_ref()).and_then(|player| player.frame.clone());
        let awaited = frame.is_none()
            && (state.player.as_ref()).is_some_and(|player| player.player.needs_ticks());
        let offline = film.is_offline_at(at);
        // Black as a player is, in every theme.
        screen
            .bg(gpui_kit::black())
            .children(frame.filter(|_| !offline).map(|frame| {
                img(ImageSource::Render(frame))
                    .size_full()
                    .rounded_md()
                    .object_fit(ObjectFit::Cover)
            }))
            .when(awaited && !offline, |screen| {
                let spins = Spinner::new().small().color(gpui_kit::white());
                screen.child(said().child(spins))
            })
            .when(offline, |screen| {
                screen.child(
                    said()
                        .text_color(gpui_kit::white())
                        .child(tr(bardo, Text::EditorMediaOffline)),
                )
            })
    }

    /// What `film` is gone through by, and what went wrong with it.
    fn film_player(
        &self,
        film: &Film,
        name: SharedString,
        cx: &Context<Self>,
    ) -> (kit::Player, Option<Div>) {
        let state = &self.stage_player;
        let bardo = self.bardo.read(cx);
        let error = (state.player.as_ref()).and_then(|player| player.player.error().cloned());
        let says = error.map(|error| match error {
            Text::EditorNoSound => Text::EditorNoSound,
            _ => Text::ReadingCannotPlay,
        });
        let heard = Heard {
            playing: state.is_playing(),
            at: state.position(),
            length: film.duration,
        };
        let act = cx.listener(|this, act: &PlayerAct, _, cx| this.act_on_stage_video(*act, cx));
        let player = kit::player(
            bardo,
            "stage-video-player",
            name,
            heard,
            state.wave.clone(),
            move |what, window, cx| act(&what, window, cx),
        );
        let says = says.map(|says| kit::said(Tone::Warning, says, bardo, cx));
        (player, says)
    }
}

/// A sentence in the middle of the picture's place.
fn said() -> Div {
    v_flex()
        .absolute()
        .inset_0()
        .p_4()
        .gap_3()
        .items_center()
        .justify_center()
        .text_center()
        .text_body()
}

/// Why there is no video to play yet, or any more, and whether Bardo is
/// at work on it.
fn said_of(bardo: &Bardo, shown: &StageVideo) -> (SharedString, bool) {
    match shown {
        StageVideo::Preparing { ready, total } => (
            bardo
                .text_with(
                    Text::StageVideoPreparing,
                    &[("ready", &ready.to_string()), ("total", &total.to_string())],
                )
                .into(),
            true,
        ),
        StageVideo::AfterRender => (tr(bardo, Text::StageVideoAfterRender), false),
        StageVideo::Stopped => (tr(bardo, Text::StageVideoStopped), false),
        StageVideo::Rendering => (tr(bardo, Text::StageVideoRendering), true),
        StageVideo::RecordingGone => (tr(bardo, Text::StageVideoRecordingGone), false),
        StageVideo::FileGone | StageVideo::Film(_) => (tr(bardo, Text::StageVideoGone), false),
    }
}

/// The same in the picture's place.
fn waiting(bardo: &Bardo, shown: &StageVideo, cx: &App) -> AnyElement {
    let (says, works) = said_of(bardo, shown);
    said()
        .text_color(crate::appearance::look(cx).tokens.text2)
        .when(works, |said| said.child(Spinner::new().small()))
        .child(div().w_full().child(says))
        .into_any_element()
}

#[cfg(test)]
mod beside_tests {
    use gpui_kit::{Context, Render, TestAppContext, Window, px, size};

    use super::*;

    struct Post;

    impl Render for Post {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let player = div().w(px(260.)).h(px(40.)).into_any_element();
            let field = div().w_full().h(px(40.)).into_any_element();
            div()
                .size_full()
                .child(beside(Some(player), FACTS, [field]))
        }
    }

    /// Palco's panel in a window 640 px wide leaves 268 px (#994).
    #[gpui_kit::test]
    fn the_post_is_never_wider_than_its_panel(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (_, cx) = cx.add_window_view(|_, _| Post);
        for (width, under) in [(268., true), (320., true), (900., false)] {
            cx.simulate_resize(size(px(width), px(600.)));
            cx.run_until_parked();
            let texts = cx.debug_bounds("stage-video-texts").unwrap();
            assert!(texts.right() <= px(width), "{texts:?} in {width}");
            assert_eq!(texts.left() == px(0.), under, "{texts:?} in {width}");
            assert!(texts.size.width >= px(FACTS.min(width)), "{texts:?}");
        }
    }
}

#[cfg(test)]
#[path = "stage_video_tests.rs"]
pub(crate) mod tests;
