//! The **graphics** of a channel or of a video (#504): the five colours,
//! the type, the corners and the line weight composed scenes are drawn in,
//! with a sample scene drawn as each field changes and what reads poorly
//! said beside its field. The same form stands on a channel's form and in
//! a video's settings; the screen that holds it saves it.

use std::sync::Arc;

use bardo_app::bardo_domain::{
    AspectRatio, ChannelDetails, ChannelId, Checker, ContentLanguage, ContrastWarning, Corners,
    Graphics, LineWeight, Rgb, STARTING_GRAPHICS, StartingGraphics, TextModelRef, TypePair,
    VideoProjectId,
};
use bardo_app::{
    Bardo, GraphicsError, NotReady, OwnGraphics, Text, VideoGraphicsView, graphics_sample,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::{Disableable as _, IndexPath, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, EventEmitter, ObjectFit, RenderImage, SharedString,
    Subscription, Window, div, img,
};

use crate::channels::{Choice, ChoiceSelect};
use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::parts::{FieldHint, FormField, FormGroup};
use crate::projects::{Frame, framed_picture, render_image};
use crate::shell::tr;

/// The longest side of the sample, in pixels: what the preview of a
/// composed scene takes too.
const SAMPLE_SIDE: u32 = 960;

/// The five colours, in the order of the form.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Colour {
    Ground,
    /// The ground at the bottom; empty for a single colour.
    GroundEnd,
    Ink,
    Accent,
    Muted,
}

impl Colour {
    const ALL: [Colour; 5] = [
        Colour::Ground,
        Colour::GroundEnd,
        Colour::Ink,
        Colour::Accent,
        Colour::Muted,
    ];

    fn label(self) -> Text {
        match self {
            Colour::Ground => Text::GraphicsGround,
            Colour::GroundEnd => Text::GraphicsGroundEnd,
            Colour::Ink => Text::GraphicsInk,
            Colour::Accent => Text::GraphicsAccent,
            Colour::Muted => Text::GraphicsMuted,
        }
    }

    fn of(self, graphics: &Graphics) -> Option<Rgb> {
        let colours = graphics.colours;
        match self {
            Colour::Ground => Some(colours.ground),
            Colour::GroundEnd => colours.ground_end,
            Colour::Ink => Some(colours.ink),
            Colour::Accent => Some(colours.accent),
            Colour::Muted => Some(colours.muted),
        }
    }

    /// What reads poorly in it.
    fn warning(self) -> Option<ContrastWarning> {
        match self {
            Colour::Ground | Colour::GroundEnd => None,
            Colour::Ink => Some(ContrastWarning::Ink),
            Colour::Accent => Some(ContrastWarning::Accent),
            Colour::Muted => Some(ContrastWarning::Muted),
        }
    }
}

/// Whose graphics the form holds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Of {
    /// A channel; `None` while it is not created yet.
    Channel(Option<ChannelId>),
    Video(VideoProjectId),
}

/// What the sample is drawn from.
#[derive(Clone, Copy, PartialEq)]
struct SampleOf {
    graphics: Graphics,
    language: ContentLanguage,
    aspect: AspectRatio,
}

/// A field changed: the screen that holds the form draws it again.
pub struct GraphicsEdited;

/// A video's graphics were saved, or it follows its channel's again: its
/// scenes may be composed again.
pub struct VideoGraphicsChanged;

pub struct GraphicsForm {
    bardo: Entity<Bardo>,
    of: Of,
    /// What is saved: what a change is told from.
    saved: OwnGraphics,
    colours: [Entity<InputState>; 5],
    start: ChoiceSelect<Option<StartingGraphics>>,
    type_pair: ChoiceSelect<TypePair>,
    corners: ChoiceSelect<Corners>,
    weight: ChoiceSelect<LineWeight>,
    propose_composed: bool,
    propose_custom: bool,
    propose_maps: bool,
    /// Who writes and who checks a custom scene of it, where it is not
    /// Settings' own (#742).
    works_with: (Option<TextModelRef>, Option<Checker>),
    language: ContentLanguage,
    aspect: AspectRatio,
    /// How many scenes saving composes again; read when a field first
    /// differs from what is saved.
    recomposed: Option<usize>,
    /// The video's part, while the form is of one.
    video: Option<VideoGraphicsView>,
    /// An ad's scenes are planned from its offer: none is proposed there.
    ad: bool,
    notice: Option<(Tone, Text)>,
    sample: Sample,
    _subscriptions: Vec<Subscription>,
}

#[derive(Default)]
struct Sample {
    of: Option<SampleOf>,
    image: Option<Arc<RenderImage>>,
    failed: bool,
}

impl EventEmitter<GraphicsEdited> for GraphicsForm {}
impl EventEmitter<VideoGraphicsChanged> for GraphicsForm {}

fn start_choices(bardo: &Bardo) -> SearchableVec<Choice<Option<StartingGraphics>>> {
    let own = Choice {
        value: None,
        title: tr(bardo, Text::GraphicsStartOwn),
    };
    let named = STARTING_GRAPHICS.map(|start| Choice {
        value: Some(start),
        title: tr(bardo, Text::StartingGraphicsName(start)),
    });
    SearchableVec::new(std::iter::once(own).chain(named).collect::<Vec<_>>())
}

fn choices<T: Copy + 'static, const N: usize>(
    bardo: &Bardo,
    all: [T; N],
    name: impl Fn(T) -> Text,
) -> SearchableVec<Choice<T>> {
    SearchableVec::new(all.map(|value| Choice {
        value,
        title: tr(bardo, name(value)),
    }))
}

impl GraphicsForm {
    pub fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let none = tr(bardo.read(cx), Text::GraphicsGroundEndNone);
        let colours = Colour::ALL.map(|colour| {
            let placeholder = match colour {
                Colour::GroundEnd => none.clone(),
                _ => "#rrggbb".into(),
            };
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        });
        let (starts, pairs, all_corners, weights) = {
            let bardo = bardo.read(cx);
            (
                start_choices(bardo),
                choices(bardo, TypePair::ALL, Text::TypePairName),
                choices(bardo, Corners::ALL, Text::CornersName),
                choices(bardo, LineWeight::ALL, Text::LineWeightName),
            )
        };
        let first = Some(IndexPath::new(0));
        let start = cx.new(|cx| SelectState::new(starts, first, window, cx));
        let type_pair = cx.new(|cx| SelectState::new(pairs, first, window, cx));
        let corners = cx.new(|cx| SelectState::new(all_corners, first, window, cx));
        let weight = cx.new(|cx| SelectState::new(weights, first, window, cx));
        let mut subscriptions: Vec<Subscription> = colours
            .iter()
            .map(|input| {
                cx.subscribe_in(input, window, |this, _, event: &InputEvent, window, cx| {
                    match event {
                        InputEvent::Change => this.edited(window, cx),
                        // What explains a field shows while it holds the
                        // focus.
                        InputEvent::Focus | InputEvent::Blur => cx.emit(GraphicsEdited),
                        _ => {}
                    }
                })
            })
            .collect();
        subscriptions.push(cx.subscribe_in(
            &start,
            window,
            |this,
             _,
             event: &SelectEvent<SearchableVec<Choice<Option<StartingGraphics>>>>,
             window,
             cx| {
                let SelectEvent::Confirm(picked) = event;
                if let Some(start) = picked.flatten() {
                    this.fill(&start.graphics, window, cx);
                }
                this.edited(window, cx);
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &type_pair,
            window,
            |this, _, _: &SelectEvent<SearchableVec<Choice<TypePair>>>, window, cx| {
                this.edited(window, cx)
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &corners,
            window,
            |this, _, _: &SelectEvent<SearchableVec<Choice<Corners>>>, window, cx| {
                this.edited(window, cx)
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &weight,
            window,
            |this, _, _: &SelectEvent<SearchableVec<Choice<LineWeight>>>, window, cx| {
                this.edited(window, cx)
            },
        ));
        Self {
            bardo,
            of: Of::Channel(None),
            saved: OwnGraphics {
                graphics: Graphics::default(),
                propose_composed: true,
                propose_custom: false,
                propose_maps: false,
            },
            colours,
            start,
            type_pair,
            corners,
            weight,
            propose_composed: true,
            propose_custom: false,
            propose_maps: false,
            works_with: (None, None),
            language: ContentLanguage::default(),
            aspect: AspectRatio::Vertical,
            recomposed: None,
            video: None,
            ad: false,
            notice: None,
            sample: Sample::default(),
            _subscriptions: subscriptions,
        }
    }

    /// Translates the choices again, after the interface language changes.
    /// What is picked stays.
    pub fn relabel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        fn again<T: Clone + PartialEq + 'static>(
            select: &ChoiceSelect<T>,
            items: SearchableVec<Choice<T>>,
            window: &mut Window,
            cx: &mut App,
        ) {
            select.update(cx, |select, cx| {
                let picked = select.selected_value().cloned();
                select.set_items(items, window, cx);
                if let Some(picked) = picked {
                    select.set_selected_value(&picked, window, cx);
                }
            });
        }
        let bardo = self.bardo.read(cx);
        let none = tr(bardo, Text::GraphicsGroundEndNone);
        let starts = start_choices(bardo);
        let pairs = choices(bardo, TypePair::ALL, Text::TypePairName);
        let corners = choices(bardo, Corners::ALL, Text::CornersName);
        let weights = choices(bardo, LineWeight::ALL, Text::LineWeightName);
        for (colour, input) in Colour::ALL.into_iter().zip(&self.colours) {
            if colour == Colour::GroundEnd {
                input.update(cx, |input, cx| {
                    input.set_placeholder(none.clone(), window, cx)
                });
            }
        }
        again(&self.start, starts, window, cx);
        again(&self.type_pair, pairs, window, cx);
        again(&self.corners, corners, window, cx);
        again(&self.weight, weights, window, cx);
    }

    /// Shows the graphics of a channel as saved, or those a new one starts
    /// with.
    pub fn show_channel(
        &mut self,
        channel: Option<(ChannelId, &ChannelDetails)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.of = Of::Channel(channel.map(|(id, _)| id));
        self.saved = match channel {
            Some((_, details)) => OwnGraphics {
                graphics: details.graphics(),
                propose_composed: details.propose_composed(),
                propose_custom: details.propose_custom(),
                propose_maps: details.propose_maps(),
            },
            None => OwnGraphics {
                graphics: self.bardo.read(cx).new_channel_graphics(),
                propose_composed: true,
                propose_custom: false,
                propose_maps: false,
            },
        };
        self.show_saved(window, cx);
    }

    /// Shows the graphics part of `video`'s settings; nothing when it
    /// cannot be read.
    pub fn show_video(
        &mut self,
        video: VideoProjectId,
        ad: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.of = Of::Video(video);
        self.ad = ad;
        self.notice = None;
        self.read_video(window, cx);
    }

    /// Reads the video again after something else in its settings changed:
    /// what is typed and not saved stays while its graphics are the same.
    pub fn refresh_video(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Of::Video(video) = self.of else {
            return;
        };
        let Ok(view) = self.bardo.read(cx).video_graphics_view(video) else {
            return;
        };
        let now = |view: &VideoGraphicsView| (view.now, view.own, view.pinned);
        if self.video.as_ref().map(now) != Some(now(&view)) {
            self.notice = None;
            self.read_video(window, cx);
            return;
        }
        self.language = view.language;
        self.aspect = view.aspect;
        self.video = Some(view);
        self.recount(cx);
        self.draw_sample(cx);
    }

    /// Shows graphics just written to the channel; what the planner may
    /// propose stays as the user left it.
    pub fn take_graphics(
        &mut self,
        graphics: Graphics,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let propose = (
            self.propose_composed,
            self.propose_custom,
            self.propose_maps,
        );
        self.saved.graphics = graphics;
        self.show_saved(window, cx);
        (
            self.propose_composed,
            self.propose_custom,
            self.propose_maps,
        ) = propose;
    }

    /// Who writes and who checks a custom scene of what the form is for:
    /// what the price beside *Propose custom scenes* is of.
    pub fn works_with(&mut self, text: Option<TextModelRef>, checker: Option<Checker>) {
        self.works_with = (text, checker);
    }

    /// Counts again the scenes saving composes: videos change elsewhere.
    pub fn recount(&mut self, cx: &mut Context<Self>) {
        self.recomposed = None;
        self.count_recomposed(cx);
        cx.notify();
    }

    fn read_video(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Of::Video(video) = self.of else {
            return;
        };
        self.video = self.bardo.read(cx).video_graphics_view(video).ok();
        if let Some(view) = &self.video {
            self.language = view.language;
            self.aspect = view.aspect;
            self.works_with = self
                .bardo
                .read(cx)
                .video_models(video)
                .map_or((None, None), |models| {
                    (Some(models.text), Some(models.checker))
                });
            self.saved = view.own.unwrap_or(OwnGraphics {
                graphics: view.now,
                propose_composed: false,
                propose_custom: false,
                propose_maps: false,
            });
        }
        self.show_saved(window, cx);
    }

    fn show_saved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let graphics = self.saved.graphics;
        self.propose_composed = self.saved.propose_composed;
        self.propose_custom = self.saved.propose_custom;
        self.propose_maps = self.saved.propose_maps;
        self.recomposed = None;
        self.fill(&graphics, window, cx);
        self.mark_start(window, cx);
        self.draw_sample(cx);
        cx.notify();
    }

    /// What the sample is written in and its shape: the channel form's
    /// language and format.
    pub fn sample_for(
        &mut self,
        language: ContentLanguage,
        aspect: AspectRatio,
        cx: &mut Context<Self>,
    ) {
        self.language = language;
        self.aspect = aspect;
        self.draw_sample(cx);
    }

    fn fill(&mut self, graphics: &Graphics, window: &mut Window, cx: &mut Context<Self>) {
        for (colour, input) in Colour::ALL.into_iter().zip(&self.colours) {
            let value = colour
                .of(graphics)
                .map(|colour| colour.to_string())
                .unwrap_or_default();
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        }
        self.type_pair.update(cx, |select, cx| {
            select.set_selected_value(&graphics.type_pair, window, cx)
        });
        self.corners.update(cx, |select, cx| {
            select.set_selected_value(&graphics.corners, window, cx)
        });
        self.weight.update(cx, |select, cx| {
            select.set_selected_value(&graphics.weight, window, cx)
        });
    }

    /// *Start from* names the starting graphics the fields hold, or none.
    fn mark_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let held = self.graphics(cx);
        let start = STARTING_GRAPHICS
            .into_iter()
            .find(|start| Some(start.graphics) == held);
        self.start.update(cx, |select, cx| {
            select.set_selected_value(&start, window, cx)
        });
    }

    fn typed(&self, colour: Colour, cx: &App) -> SharedString {
        let index = Colour::ALL.iter().position(|one| *one == colour);
        self.colours[index.unwrap_or_default()].read(cx).value()
    }

    /// The colour typed in a field, or `None` for one that is not written
    /// as a colour.
    fn colour(&self, colour: Colour, cx: &App) -> Option<Rgb> {
        Rgb::parse(self.typed(colour, cx).trim())
    }

    /// The graphics the form holds; `None` while a colour is not written
    /// as one.
    pub fn graphics(&self, cx: &App) -> Option<Graphics> {
        let ground_end = match self.typed(Colour::GroundEnd, cx).trim() {
            "" => None,
            typed => Some(Rgb::parse(typed)?),
        };
        Some(Graphics {
            colours: bardo_app::bardo_domain::GraphicsColours {
                ground: self.colour(Colour::Ground, cx)?,
                ground_end,
                ink: self.colour(Colour::Ink, cx)?,
                accent: self.colour(Colour::Accent, cx)?,
                muted: self.colour(Colour::Muted, cx)?,
            },
            type_pair: *self.type_pair.read(cx).selected_value()?,
            corners: *self.corners.read(cx).selected_value()?,
            weight: *self.weight.read(cx).selected_value()?,
        })
    }

    pub fn propose_composed(&self) -> bool {
        self.propose_composed
    }

    pub fn propose_custom(&self) -> bool {
        self.propose_custom
    }

    pub fn propose_maps(&self) -> bool {
        self.propose_maps
    }

    fn held(&self, cx: &App) -> Option<OwnGraphics> {
        Some(OwnGraphics {
            graphics: self.graphics(cx)?,
            propose_composed: self.propose_composed,
            propose_custom: self.propose_custom,
            propose_maps: self.propose_maps,
        })
    }

    fn edited(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.notice = None;
        self.mark_start(window, cx);
        self.count_recomposed(cx);
        self.draw_sample(cx);
        cx.emit(GraphicsEdited);
        cx.notify();
    }

    /// Reads how many scenes saving composes again, the first time the
    /// graphics differ from what is saved.
    fn count_recomposed(&mut self, cx: &App) {
        let differs = self
            .graphics(cx)
            .is_some_and(|held| held != self.saved.graphics);
        if !differs {
            self.recomposed = None;
            return;
        }
        if self.recomposed.is_some() {
            return;
        }
        self.recomposed = match self.of {
            Of::Channel(None) => None,
            Of::Channel(Some(channel)) => {
                self.bardo.read(cx).scenes_following_graphics(channel).ok()
            }
            // A pinned video's scenes stay as they are.
            Of::Video(_) => self
                .video
                .as_ref()
                .filter(|view| !view.pinned)
                .map(|view| view.composed),
        };
    }

    /// Draws the sample of what the form holds off the window's thread;
    /// the last one stays while a colour is being typed.
    fn draw_sample(&mut self, cx: &mut Context<Self>) {
        let Some(graphics) = self.graphics(cx) else {
            return;
        };
        let of = SampleOf {
            graphics,
            language: self.language,
            aspect: self.aspect,
        };
        if self.sample.of == Some(of) {
            return;
        }
        self.sample.of = Some(of);
        let sample = graphics_sample(of.graphics, of.language, of.aspect);
        cx.spawn(async move |this, cx| {
            let frame = cx
                .background_executor()
                .spawn(async move { sample.draw(SAMPLE_SIDE) })
                .await;
            this.update(cx, |this, cx| {
                // A newer sample was asked for meanwhile.
                if this.sample.of != Some(of) {
                    return;
                }
                match frame.ok().and_then(render_image) {
                    Some(image) => {
                        // The last one leaves the window's atlas.
                        if let Some(old) = this.sample.image.replace(image) {
                            cx.drop_image(old, None);
                        }
                        this.sample.failed = false;
                    }
                    None => this.sample.failed = true,
                }
                cx.emit(GraphicsEdited);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// *Save graphics*, in a video's settings.
    fn save_video(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Of::Video(video), Some(own)) = (self.of, self.held(cx)) else {
            return;
        };
        let saved = self.bardo.read(cx).save_video_graphics(video, own);
        self.answered(saved, Some(Text::GraphicsSaved), window, cx);
    }

    /// *Follow the channel's again*: the video drops the copy it keeps.
    fn follow_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Of::Video(video) = self.of else {
            return;
        };
        let dropped = self.bardo.read(cx).follow_graphics_again(video);
        self.answered(dropped, None, window, cx);
    }

    fn answered(
        &mut self,
        result: Result<(), GraphicsError>,
        done: Option<Text>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(()) => {
                self.read_video(window, cx);
                self.notice = done.map(|text| (Tone::Success, text));
                cx.emit(VideoGraphicsChanged);
            }
            Err(error) => self.notice = Some((Tone::Danger, error.message())),
        }
        cx.notify();
    }

    fn sample_picture(&self, cx: &App) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let none = match self.sample.failed {
            true => tr(bardo, Text::GraphicsSampleFailed),
            false => SharedString::default(),
        };
        framed_picture(
            self.sample
                .image
                .clone()
                .filter(|_| !self.sample.failed)
                .map(|image| {
                    img(image)
                        .size_full()
                        .object_fit(ObjectFit::Contain)
                        .into_any_element()
                }),
            none,
            Frame::sample(self.aspect == AspectRatio::Vertical),
            cx,
        )
    }

    fn colour_field(&self, index: usize, window: &Window, cx: &App) -> FormField {
        let bardo = self.bardo.read(cx);
        let colour = Colour::ALL[index];
        let input = &self.colours[index];
        let typed = self.typed(colour, cx);
        let read = Rgb::parse(typed.trim());
        let empty = colour == Colour::GroundEnd && typed.trim().is_empty();
        let warning = colour
            .warning()
            .zip(self.graphics(cx))
            .filter(|(warning, held)| held.contrast_warnings().contains(warning))
            .map(|(warning, _)| {
                kit::notice(
                    Tone::Warning,
                    tr(bardo, Text::GraphicsContrast(warning)),
                    cx,
                )
                .text_caption()
            });
        FormField::new(
            tr(bardo, colour.label()),
            h_flex()
                .relative()
                .gap_2()
                .items_center()
                .child(kit::colour_swatch(read, cx))
                .child(div().flex_1().min_w_0().child(kit::input(input)))
                .debug_selector(move || format!("graphics-colour-{index}")),
        )
        .error((read.is_none() && !empty).then(|| tr(bardo, Text::GraphicsColourInvalid)))
        .hint((colour == Colour::GroundEnd).then(|| {
            guide::hint(
                bardo,
                tr(bardo, Text::GraphicsGroundEndHint),
                guide::refs::CHANNELS_GRAPHICS,
                kit::holds_focus(input, window, cx),
            )
        }))
        .after(warning)
    }

    /// The line that says how many scenes saving composes again.
    pub fn recomposed_line(&self, cx: &App) -> Option<AnyElement> {
        let scenes = self.recomposed?;
        let channel = matches!(self.of, Of::Channel(_));
        let bardo = self.bardo.read(cx);
        let text = match (channel, scenes) {
            (true, 0) => tr(bardo, Text::GraphicsRecomposesNone),
            (false, 0) => return None,
            (true, _) => counted(
                bardo,
                scenes,
                Text::GraphicsRecomposesOne,
                Text::GraphicsRecomposesMany,
            ),
            (false, _) => counted(
                bardo,
                scenes,
                Text::GraphicsVideoRecomposesOne,
                Text::GraphicsVideoRecomposesMany,
            ),
        };
        Some(
            kit::notice(Tone::Info, text, cx)
                .text_caption()
                .into_any_element(),
        )
    }

    /// The choices beside the sample, one under the other.
    fn shapes(&self, cx: &App) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let fields = [
            FormField::new(tr(bardo, Text::GraphicsStart), kit::select(&self.start)),
            FormField::new(
                tr(bardo, Text::GraphicsTypePair),
                kit::select(&self.type_pair),
            ),
            FormField::new(tr(bardo, Text::GraphicsCorners), kit::select(&self.corners)),
            FormField::new(tr(bardo, Text::GraphicsWeight), kit::select(&self.weight)),
        ];
        v_flex()
            .w_full()
            .gap_3()
            .children(
                fields
                    .into_iter()
                    .enumerate()
                    .map(|(ix, field)| kit::form_field(field, (usize::MAX, ix), None, cx)),
            )
            .into_any_element()
    }

    /// The sample and the choices beside it, then the colours.
    fn group(&self, note: Text, window: &Window, cx: &mut Context<Self>) -> FormGroup {
        let propose = cx.listener(|this, checked: &bool, window, cx| {
            this.propose_composed = *checked;
            this.edited(window, cx);
        });
        let propose_custom = cx.listener(|this, checked: &bool, window, cx| {
            this.propose_custom = *checked;
            // It says what it takes, so whether this computer has it is
            // worth knowing now: the test is hidden and free.
            if *checked {
                crate::browsers::test_once(&this.bardo, cx);
            }
            this.edited(window, cx);
        });
        let propose_maps = cx.listener(|this, checked: &bool, window, cx| {
            this.propose_maps = *checked;
            this.edited(window, cx);
        });
        let bardo = self.bardo.read(cx);
        let mut group = FormGroup::new(tr(bardo, Text::FormGroupGraphics))
            .note(FieldHint {
                text: tr(bardo, note),
                more: Some((
                    tr(bardo, Text::GuideMoreInGuide),
                    guide::refs::CHANNELS_GRAPHICS,
                )),
                shown: true,
            })
            .field(
                FormField::unlabeled(self.sample_picture(cx))
                    .hint(FieldHint::always(tr(bardo, Text::GraphicsSample))),
            )
            .field(FormField::unlabeled(self.shapes(cx)));
        for index in 0..Colour::ALL.len() {
            group = group.field(self.colour_field(index, window, cx));
        }
        if !self.ad {
            group = group.field(
                FormField::unlabeled(
                    kit::checkbox(
                        "graphics-propose",
                        tr(bardo, Text::GraphicsPropose),
                        self.propose_composed,
                    )
                    .on_click(propose),
                )
                .hint(FieldHint::always(tr(bardo, Text::GraphicsProposeHint)))
                .wide(),
            );
            let (text, checker) = self.works_with.clone();
            let hint = match bardo.custom_scene_price(text, checker) {
                Some(price) => bardo
                    .text_with(
                        Text::GraphicsProposeCustomHint,
                        &[("price", &bardo.money(price))],
                    )
                    .into(),
                None => tr(bardo, Text::GraphicsProposeCustomHintPlan),
            };
            group = group.field(
                FormField::unlabeled(
                    kit::checkbox(
                        "graphics-propose-custom",
                        tr(bardo, Text::GraphicsProposeCustom),
                        self.propose_custom,
                    )
                    .on_click(propose_custom),
                )
                .hint(FieldHint::always(hint))
                .wide(),
            );
            // A computer with no Blender that passed its test never hears of
            // 3D here; one that had it can still turn it off.
            let draws = bardo.blender_room().may_draw() != Err(NotReady::Test);
            if draws || self.propose_maps || self.saved.propose_maps {
                group = group.field(
                    FormField::unlabeled(
                        kit::checkbox(
                            "graphics-propose-maps",
                            tr(bardo, Text::GraphicsProposeMaps),
                            self.propose_maps,
                        )
                        .on_click(propose_maps),
                    )
                    .hint(FieldHint::always(tr(bardo, Text::GraphicsProposeMapsHint)))
                    .wide(),
                );
            }
        }
        group
    }

    /// The first colour typed that is none.
    pub fn wrong_colour(&self, cx: &App) -> Option<kit::LeadTo> {
        let wrong = |(colour, _): &(Colour, &Entity<InputState>)| {
            let typed = self.typed(*colour, cx);
            let empty = *colour == Colour::GroundEnd && typed.trim().is_empty();
            !empty && Rgb::parse(typed.trim()).is_none()
        };
        let (_, field) = (Colour::ALL.into_iter().zip(&self.colours)).find(wrong)?;
        Some(kit::LeadTo::field(field, cx))
    }

    #[cfg(test)]
    pub fn type_a_wrong_colour(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.colours[0].update(cx, |input, cx| input.set_value("zz", window, cx));
    }

    /// What the graphics start from, by name: a named one, or the user's
    /// own mix.
    pub fn start_name(&self, cx: &App) -> SharedString {
        let start = self.start.read(cx).selected_value().copied().flatten();
        let bardo = self.bardo.read(cx);
        match start {
            Some(start) => tr(bardo, Text::StartingGraphicsName(start)),
            None => tr(bardo, Text::GraphicsStartOwn),
        }
    }

    /// The group on a channel's form, saved with it.
    pub fn channel_group(&self, window: &Window, cx: &mut Context<Self>) -> FormGroup {
        self.group(Text::GraphicsHint, window, cx)
    }

    /// The copy a published video keeps, with the way back to what its
    /// channel or its own settings hold.
    fn kept(&self, view: &VideoGraphicsView, cx: &mut Context<Self>) -> AnyElement {
        let follow = cx.listener(|this, _: &ClickEvent, window, cx| this.follow_again(window, cx));
        let bardo = self.bardo.read(cx);
        let (label, composed) = (
            match view.own {
                Some(_) => Text::GraphicsFollowAgainOwn,
                None => Text::GraphicsFollowAgain,
            },
            match view.composed_again {
                0 => tr(bardo, Text::GraphicsFollowSame),
                scenes => counted(
                    bardo,
                    scenes,
                    Text::GraphicsFollowRecomposesOne,
                    Text::GraphicsFollowRecomposesMany,
                ),
            },
        );
        v_flex()
            .w_full()
            .gap_2()
            .child(kit::notice(Tone::Info, tr(bardo, Text::GraphicsKept), cx))
            .child(kit::field_note(tr(bardo, Text::GraphicsKeptHint), cx))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .flex_wrap()
                    .child(
                        kit::button("graphics-follow", tr(bardo, label), kit::Rank::Secondary)
                            .on_click(follow),
                    )
                    .child(kit::field_note(composed, cx)),
            )
            .into_any_element()
    }
}

/// `one` or `many`, by how many scenes.
pub fn counted(bardo: &Bardo, scenes: usize, one: Text, many: Text) -> SharedString {
    match scenes {
        1 => tr(bardo, one),
        _ => bardo.text_with(many, &[("n", &scenes.to_string())]).into(),
    }
}

/// The graphics part of a video's settings, saved on its own.
impl Render for GraphicsForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(view) = self.video.clone() else {
            return div().into_any_element();
        };
        let kept = view.pinned.then(|| self.kept(&view, cx));
        let group = if view.own.is_some() {
            let held = self.held(cx);
            let changed = held != Some(self.saved);
            let save = cx.listener(|this, _: &ClickEvent, window, cx| this.save_video(window, cx));
            let mut group = self.group(Text::GraphicsVideoHint, window, cx);
            let bardo = self.bardo.read(cx);
            group = group.bodies(self.recomposed_line(cx)).body(
                h_flex().gap_2().items_center().flex_wrap().child(
                    kit::button(
                        "graphics-save",
                        tr(bardo, Text::GraphicsSave),
                        kit::Rank::Secondary,
                    )
                    .disabled(!changed || held.is_none())
                    .on_click(save),
                ),
            );
            group
        } else {
            let bardo = self.bardo.read(cx);
            let group = FormGroup::new(tr(bardo, Text::FormGroupGraphics));
            match view.pinned {
                true => group,
                false => group.note(FieldHint::always(tr(bardo, Text::GraphicsFollowsChannel))),
            }
        };
        let bardo = self.bardo.read(cx);
        let notice = self
            .notice
            .map(|(tone, text)| kit::said(tone, text, bardo, cx).text_caption());
        v_flex()
            .w_full()
            .gap_3()
            .child(kit::form_group(group, 0, 2, None, cx))
            .children(kept)
            .children(notice)
            .into_any_element()
    }
}
