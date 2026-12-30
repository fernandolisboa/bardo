//! Channels screen: the channels as a collection, the create/edit form as
//! its inspector.
//! Rules and persistence live in `bardo_app`; this file only maps the form to
//! a `ChannelDraft` and errors back to fields.

use bardo_app::bardo_domain::{
    CaptionHighlight, CaptionStyle, Channel, ChannelDetails, ChannelDraft, ChannelFieldError,
    ChannelId, ClipFit, ClipModelRef, ContentLanguage, Country, Finish, ModelName, MotionDefault,
    MotionPattern, MotionStrength, PersonaId, ProductionMode, ResearchDepth, ReviewKind,
    ReviewSwitches, StretchLimit, StyleChoice, TakeModel, ThumbnailLook, Transition,
    TransitionKind, VideoFormat, frame_time,
};
use std::cell::Cell;
use std::rc::Rc;

use bardo_app::bardo_domain::ProjectId;
use bardo_app::{
    BarSaid, Bardo, ChannelError, CheckerError, Control, Destination, GuideRef, MainSave,
    MoveBlock, SaveBar, Text, TourAnchor,
};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::{ActiveTheme as _, IndexPath, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, FocusHandle, ScrollHandle, SharedString, Subscription,
    Window, div, point, px,
};

use crate::empties;
use crate::graphics::{GraphicsEdited, GraphicsForm};
use crate::icons;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::leaving::{self, Leaving, RecordForm};
use crate::model_picker::{ModelPicker, OnModel};
use crate::parts::{
    Action, Collection, CollectionKind, EmptyState, FieldHint, Fold, Form, FormField, FormGroup,
    FormHeading, Header, Inspector, More, MoreItem, ScreenParts, Tile,
};
use crate::shell::tr;
use crate::style_in_use::{StyleTarget, StyleUsePanel, SuggestionsApplied};
use crate::{guide, layout, library};

/// One option of a select: a domain value and its translated name.
#[derive(Clone)]
pub(crate) struct Choice<T> {
    pub(crate) value: T,
    pub(crate) title: SharedString,
}

impl<T: Clone + PartialEq> SearchableListItem for Choice<T> {
    type Value = T;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn value(&self) -> &T {
        &self.value
    }
}

pub(crate) type ChoiceSelect<T> = Entity<SelectState<SearchableVec<Choice<T>>>>;

fn language_choices(bardo: &Bardo) -> SearchableVec<Choice<ContentLanguage>> {
    SearchableVec::new(ContentLanguage::ALL.map(|value| Choice {
        value,
        title: tr(bardo, Text::ContentLanguageName(value)),
    }))
}

fn country_choices(bardo: &Bardo) -> SearchableVec<Choice<Country>> {
    SearchableVec::new(Country::ALL.map(|value| Choice {
        value,
        title: tr(bardo, Text::CountryName(value)),
    }))
}

/// "No default persona" first, then the profile's personas by name. A
/// list that cannot be read offers only "none".
fn persona_choices(bardo: &Bardo) -> SearchableVec<Choice<Option<PersonaId>>> {
    let none = Choice {
        value: None,
        title: tr(bardo, Text::ChannelPersonaNone),
    };
    let personas = bardo.personas().unwrap_or_default();
    SearchableVec::new(
        std::iter::once(none)
            .chain(personas.into_iter().map(|persona| Choice {
                value: Some(persona.id),
                title: SharedString::from(persona.details.name().to_owned()),
            }))
            .collect::<Vec<_>>(),
    )
}

/// A take model by name and provider: Seedance 2.5 comes through
/// Higgsfield and from BytePlus.
pub(crate) fn take_model_title(bardo: &Bardo, model: &TakeModel) -> String {
    format!(
        "{} · {}",
        model.name,
        bardo.text(Text::ProviderName(model.id.provider()))
    )
}

fn caption_style_choices(bardo: &Bardo) -> SearchableVec<Choice<CaptionStyle>> {
    SearchableVec::new(CaptionStyle::ALL.map(|value| Choice {
        value,
        title: tr(bardo, Text::CaptionStyleName(value)),
    }))
}

fn caption_highlight_choices(bardo: &Bardo) -> SearchableVec<Choice<CaptionHighlight>> {
    SearchableVec::new(CaptionHighlight::ALL.map(|value| Choice {
        value,
        title: tr(bardo, Text::CaptionHighlightName(value)),
    }))
}

fn thumbnail_look_choices(bardo: &Bardo) -> SearchableVec<Choice<ThumbnailLook>> {
    SearchableVec::new(ThumbnailLook::ALL.map(|value| Choice {
        value,
        title: tr(bardo, Text::ThumbnailLookName(value)),
    }))
}

fn finish_choices(bardo: &Bardo) -> SearchableVec<Choice<Finish>> {
    SearchableVec::new(Finish::ALL.map(|value| Choice {
        value,
        title: tr(bardo, Text::FinishName(value)),
    }))
}

fn format_choices(bardo: &Bardo) -> SearchableVec<Choice<VideoFormat>> {
    SearchableVec::new(VideoFormat::ALL.map(|value| Choice {
        value,
        title: tr(bardo, Text::VideoFormatName(value)),
    }))
}

fn production_choices(bardo: &Bardo) -> SearchableVec<Choice<ProductionMode>> {
    SearchableVec::new(ProductionMode::ALL.map(|value| Choice {
        value,
        title: tr(bardo, Text::ProductionModeName(value)),
    }))
}

/// Whether scene clips start as drafts (#604): off first, as before drafts.
const CLIP_DRAFTS: [bool; 2] = [false, true];

fn clip_drafts_choices(bardo: &Bardo) -> SearchableVec<Choice<bool>> {
    SearchableVec::new(CLIP_DRAFTS.map(|value| Choice {
        value,
        title: tr(bardo, Text::ClipDraftsName(value)),
    }))
}

fn clip_fit_choices(bardo: &Bardo) -> SearchableVec<Choice<ClipFit>> {
    SearchableVec::new(ClipFit::ALL.map(|value| Choice {
        value,
        title: tr(bardo, Text::ClipFitName(value)),
    }))
}

/// Each limit with what it means for a 10 second clip.
fn stretch_limit_choices(bardo: &Bardo) -> SearchableVec<Choice<StretchLimit>> {
    SearchableVec::new(
        StretchLimit::choices()
            .map(|value| Choice {
                value,
                title: SharedString::from(bardo.text_with(
                    Text::StretchLimitChoice,
                    &[
                        ("percent", &value.percent().to_string()),
                        ("seconds", &bardo.seconds(value.longest(10))),
                    ],
                )),
            })
            .collect::<Vec<_>>(),
    )
}

/// The channel's notes first, then the catalog in its own order.
fn style_choices(bardo: &Bardo) -> SearchableVec<Choice<StyleChoice>> {
    SearchableVec::new(
        StyleChoice::all()
            .map(|value| Choice {
                value,
                title: tr(bardo, Text::VisualStyleName(value)),
            })
            .collect::<Vec<_>>(),
    )
}

fn transition_choices(bardo: &Bardo) -> SearchableVec<Choice<TransitionKind>> {
    SearchableVec::new(TransitionKind::ALL.map(|value| Choice {
        value,
        title: tr(bardo, Text::TransitionName(value)),
    }))
}

fn motion_choices(bardo: &Bardo) -> SearchableVec<Choice<MotionPattern>> {
    SearchableVec::new(
        MotionPattern::all()
            .into_iter()
            .map(|value| Choice {
                value,
                title: tr(
                    bardo,
                    match value {
                        MotionPattern::None => Text::MotionNone,
                        MotionPattern::Varied => Text::MotionVaried,
                        MotionPattern::Same(kind) => Text::MotionName(kind),
                    },
                ),
            })
            .collect::<Vec<_>>(),
    )
}

fn motion_strength_choices(bardo: &Bardo) -> SearchableVec<Choice<MotionStrength>> {
    SearchableVec::new(MotionStrength::ALL.map(|value| Choice {
        value,
        title: tr(bardo, Text::MotionStrengthName(value)),
    }))
}

/// Whether moving stills get depth (#480).
const MOTION_DEPTHS: [bool; 2] = [true, false];

fn motion_depth_choices(bardo: &Bardo) -> SearchableVec<Choice<bool>> {
    SearchableVec::new(MOTION_DEPTHS.map(|value| Choice {
        value,
        title: tr(bardo, Text::MotionDepthName(value)),
    }))
}

/// Every length a transition can be set to, in frames.
fn transition_lengths() -> Vec<u32> {
    (Transition::MIN_FRAMES..=Transition::MAX_FRAMES)
        .step_by(Transition::STEP_FRAMES as usize)
        .collect()
}

fn transition_length_choices(bardo: &Bardo) -> SearchableVec<Choice<u32>> {
    SearchableVec::new(
        transition_lengths()
            .into_iter()
            .map(|value| Choice {
                value,
                title: bardo.seconds(frame_time(u64::from(value))).into(),
            })
            .collect::<Vec<_>>(),
    )
}

fn index_of<T: PartialEq>(all: &[T], value: &T) -> Option<IndexPath> {
    all.iter().position(|v| v == value).map(IndexPath::new)
}

/// Field errors each input shows, and clears once the user edits it.
const NAME_ERRORS: &[ChannelFieldError] = &[
    ChannelFieldError::NameRequired,
    ChannelFieldError::NameTooLong,
];
const NICHE_ERRORS: &[ChannelFieldError] = &[ChannelFieldError::NicheTooLong];
const THEME_ERRORS: &[ChannelFieldError] = &[
    ChannelFieldError::TooManyThemes,
    ChannelFieldError::ThemeTooLong,
];
const AESTHETIC_NOTES_ERRORS: &[ChannelFieldError] = &[ChannelFieldError::AestheticNotesTooLong];

/// The group of a channel's form that starts its second column where the
/// window has room for two: what the channel is, then how its videos are
/// made.
const VIDEOS: usize = 3;

/// The groups a new channel can do without: closed under what it needs,
/// each saying the values it starts with (#871).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Extra {
    Look,
    Videos,
    Production,
    Editing,
    Graphics,
}

impl Extra {
    fn id(self) -> &'static str {
        match self {
            Extra::Look => "channel-look",
            Extra::Videos => "channel-videos",
            Extra::Production => "channel-production",
            Extra::Editing => "channel-editing",
            Extra::Graphics => "channel-graphics",
        }
    }

    /// What a tour or a pointer lights in it: lit, it opens.
    fn control(self) -> Option<Control> {
        match self {
            Extra::Look => Some(Control::ChannelLook),
            Extra::Editing => None,
            Extra::Videos => Some(Control::ChannelFormat),
            Extra::Production => Some(Control::ChannelDefaults),
            Extra::Graphics => Some(Control::ChannelGraphics),
        }
    }

    /// The fields in it that the user can type wrong.
    fn errors(self) -> &'static [&'static [ChannelFieldError]] {
        match self {
            Extra::Look => &[THEME_ERRORS, AESTHETIC_NOTES_ERRORS],
            _ => &[],
        }
    }
}

/// What the form footer says after the last action.
enum Notice {
    Saved,
    Error(Text),
    /// The channel went to another project: the text says where.
    Moved(SharedString),
}

/// Move to another project, while open under the form (#333).
struct Moving {
    /// What stops the move now; the picker shows only when nothing does.
    blocks: Vec<MoveBlock>,
    /// The other active projects; `None` until there is one.
    target: Option<ChoiceSelect<ProjectId>>,
    error: Option<Text>,
}

pub struct ChannelsScreen {
    /// The list's focus: the arrows open another record.
    list_keys: FocusHandle,
    /// The record asked for while this one has words not saved.
    leaving: Leaving<Self>,
    bardo: Entity<Bardo>,
    channels: Vec<Channel>,
    load_failed: bool,
    /// The channel being edited; `None` while creating a new one.
    editing: Option<ChannelId>,
    /// The default style (#383) of the channel being edited.
    default_style: Entity<StyleUsePanel>,
    name: Entity<InputState>,
    niche: Entity<InputState>,
    themes: Entity<TextareaState>,
    aesthetic_notes: Entity<TextareaState>,
    language: ChoiceSelect<ContentLanguage>,
    country: ChoiceSelect<Country>,
    persona: ChoiceSelect<Option<PersonaId>>,
    /// The picked clip and take models; `None` follows the default.
    clip_model: Option<ClipModelRef>,
    take_model: Option<ClipModelRef>,
    /// The channel's own picture model (#573); `None` follows Settings.
    picture_model: Option<bardo_app::bardo_domain::ImageModelRef>,
    /// The channel's text model; `None` follows Settings.
    text_model: Option<bardo_app::bardo_domain::TextModelRef>,
    /// Who does the channel's AI checks (#787); `None` follows Settings.
    checker: Option<bardo_app::bardo_domain::Checker>,
    /// The AI reviews that run by themselves on its videos (#789).
    reviews: ReviewSwitches,
    /// The depth its dossiers are researched at; `None` follows Settings
    /// (#436).
    research_depth: Option<ResearchDepth>,
    caption_style: ChoiceSelect<CaptionStyle>,
    caption_highlight: ChoiceSelect<CaptionHighlight>,
    thumbnail_look: ChoiceSelect<ThumbnailLook>,
    /// The finish of the channel's new cuts (#445).
    finish: ChoiceSelect<Finish>,
    format: ChoiceSelect<VideoFormat>,
    production: ChoiceSelect<ProductionMode>,
    style: ChoiceSelect<StyleChoice>,
    clip_fit: ChoiceSelect<ClipFit>,
    /// Drafts first for scene clips (#604).
    clip_drafts: ChoiceSelect<bool>,
    stretch_limit: ChoiceSelect<StretchLimit>,
    transition: ChoiceSelect<TransitionKind>,
    transition_length: ChoiceSelect<u32>,
    motion: ChoiceSelect<MotionPattern>,
    motion_strength: ChoiceSelect<MotionStrength>,
    /// Whether new cuts move stills with depth (#480).
    motion_depth: ChoiceSelect<bool>,
    /// How its composed scenes are drawn (#504).
    graphics: Entity<GraphicsForm>,
    field_errors: Vec<ChannelFieldError>,
    notice: Option<Notice>,
    moving: Option<Moving>,
    /// The form's scroll, so the tour brings its fields into view.
    form_scroll: ScrollHandle,
    /// The form as it was last filled: *Save* is on while it differs.
    pristine: ChannelDraft,
    /// The saved channel the form was filled from; `None` for a new one.
    filled: Option<ChannelDetails>,
    /// The open project, to tell when another one opened.
    project: Option<ProjectId>,
    /// The user picked what the form shows (a channel, or *New channel*):
    /// it stays. Otherwise the screen opens on the channel used last.
    picked: bool,
    /// The groups of a new channel's form that the user opened.
    opened: Vec<Extra>,
    /// The group *Save* was refused for, and whether it still has to come
    /// into view.
    refused: Option<(Extra, Rc<Cell<bool>>)>,
    _subscriptions: Vec<Subscription>,
}

impl ChannelsScreen {
    /// The name and the niche.
    #[cfg(test)]
    pub(crate) fn fields_for_tests(&self) -> (Entity<InputState>, Entity<InputState>) {
        (self.name.clone(), self.niche.clone())
    }

    #[cfg(test)]
    pub(crate) fn scroll_for_tests(&self) -> ScrollHandle {
        self.form_scroll.clone()
    }

    pub fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (channels, load_failed) = match bardo.read(cx).channels() {
            Ok(channels) => (channels, false),
            Err(_) => (Vec::new(), true),
        };

        let name = cx.new(|cx| InputState::new(window, cx));
        let niche = cx.new(|cx| InputState::new(window, cx));
        let themes = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 10));
        let aesthetic_notes = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 10));

        let defaults = ChannelDraft::default();
        let (languages, countries, personas, caption_styles) = {
            let bardo = bardo.read(cx);
            (
                language_choices(bardo),
                country_choices(bardo),
                persona_choices(bardo),
                caption_style_choices(bardo),
            )
        };
        let caption_highlights = caption_highlight_choices(bardo.read(cx));
        let thumbnail_looks = thumbnail_look_choices(bardo.read(cx));
        let finishes = finish_choices(bardo.read(cx));
        let (transitions, transition_lengths_list, formats, motions, strengths) = {
            let bardo = bardo.read(cx);
            (
                transition_choices(bardo),
                transition_length_choices(bardo),
                format_choices(bardo),
                motion_choices(bardo),
                motion_strength_choices(bardo),
            )
        };
        let language = cx.new(|cx| {
            let selected = index_of(&ContentLanguage::ALL, &defaults.language);
            SelectState::new(languages, selected, window, cx)
        });
        let country = cx.new(|cx| {
            let selected = index_of(&Country::ALL, &defaults.country);
            SelectState::new(countries, selected, window, cx).searchable(true)
        });
        let persona = cx.new(|cx| {
            SelectState::new(personas, Some(IndexPath::new(0)), window, cx).searchable(true)
        });
        let caption_style = cx.new(|cx| {
            let selected = index_of(&CaptionStyle::ALL, &defaults.caption_style);
            SelectState::new(caption_styles, selected, window, cx)
        });
        let caption_highlight = cx.new(|cx| {
            let selected = index_of(&CaptionHighlight::ALL, &defaults.caption_highlight);
            SelectState::new(caption_highlights, selected, window, cx)
        });
        let thumbnail_look = cx.new(|cx| {
            let selected = index_of(&ThumbnailLook::ALL, &defaults.thumbnail_look);
            SelectState::new(thumbnail_looks, selected, window, cx)
        });
        let finish = cx.new(|cx| {
            let selected = index_of(&Finish::ALL, &defaults.finish);
            SelectState::new(finishes, selected, window, cx)
        });
        let format = cx.new(|cx| {
            let selected = index_of(&VideoFormat::ALL, &defaults.format);
            SelectState::new(formats, selected, window, cx)
        });
        let productions = production_choices(bardo.read(cx));
        let production = cx.new(|cx| {
            let selected = index_of(&ProductionMode::ALL, &defaults.production);
            SelectState::new(productions, selected, window, cx)
        });
        let styles = style_choices(bardo.read(cx));
        let style = cx.new(|cx| {
            let all: Vec<StyleChoice> = StyleChoice::all().collect();
            let selected = index_of(&all, &defaults.style);
            SelectState::new(styles, selected, window, cx).searchable(true)
        });
        let clip_fits = clip_fit_choices(bardo.read(cx));
        let clip_fit = cx.new(|cx| {
            let selected = index_of(&ClipFit::ALL, &defaults.clip_fit);
            SelectState::new(clip_fits, selected, window, cx)
        });
        let clip_drafts_list = clip_drafts_choices(bardo.read(cx));
        let clip_drafts = cx.new(|cx| {
            let selected = index_of(&CLIP_DRAFTS, &defaults.clip_drafts);
            SelectState::new(clip_drafts_list, selected, window, cx)
        });
        let stretch_limits = stretch_limit_choices(bardo.read(cx));
        let stretch_limit = cx.new(|cx| {
            let all: Vec<StretchLimit> = StretchLimit::choices().collect();
            let selected = index_of(&all, &defaults.stretch_limit);
            SelectState::new(stretch_limits, selected, window, cx)
        });
        let transition = cx.new(|cx| {
            let selected = index_of(&TransitionKind::ALL, &defaults.transition.kind);
            SelectState::new(transitions, selected, window, cx)
        });
        let transition_length = cx.new(|cx| {
            let selected = index_of(&transition_lengths(), &defaults.transition.frames());
            SelectState::new(transition_lengths_list, selected, window, cx)
        });
        let motion = cx.new(|cx| {
            let selected = index_of(&MotionPattern::all(), &defaults.motion.pattern);
            SelectState::new(motions, selected, window, cx)
        });
        let motion_strength = cx.new(|cx| {
            let selected = index_of(&MotionStrength::ALL, &defaults.motion.strength);
            SelectState::new(strengths, selected, window, cx)
        });
        let motion_depth_list = motion_depth_choices(bardo.read(cx));
        let motion_depth = cx.new(|cx| {
            let selected = index_of(&MOTION_DEPTHS, &defaults.motion.depth);
            SelectState::new(motion_depth_list, selected, window, cx)
        });

        let mut subscriptions = vec![
            cx.subscribe(&name, |this, _, event, cx| {
                this.edited(NAME_ERRORS, event, cx)
            }),
            cx.subscribe(&niche, |this, _, event, cx| {
                this.edited(NICHE_ERRORS, event, cx)
            }),
            cx.subscribe(&themes, |this, _, event, cx| {
                this.edited(THEME_ERRORS, event, cx)
            }),
            cx.subscribe(&aesthetic_notes, |this, _, event, cx| {
                this.edited(AESTHETIC_NOTES_ERRORS, event, cx)
            }),
            cx.observe_in(&bardo, window, |this, _, window, cx| {
                this.relabel(window, cx)
            }),
            // The line under the mode says what the picked one makes.
            cx.subscribe(
                &production,
                |_, _, _: &SelectEvent<SearchableVec<Choice<ProductionMode>>>, cx| cx.notify(),
            ),
            // The limit shows only while clips are stretched.
            cx.subscribe(
                &clip_fit,
                |_, _, _: &SelectEvent<SearchableVec<Choice<ClipFit>>>, cx| cx.notify(),
            ),
        ];

        // The sample scene is written in the channel's language, in its
        // format.
        subscriptions.push(cx.subscribe(
            &language,
            |this, _, _: &SelectEvent<SearchableVec<Choice<ContentLanguage>>>, cx| {
                this.sample_graphics(cx)
            },
        ));
        subscriptions.push(cx.subscribe(
            &format,
            |this, _, _: &SelectEvent<SearchableVec<Choice<VideoFormat>>>, cx| {
                this.sample_graphics(cx)
            },
        ));
        let graphics = cx.new(|cx| GraphicsForm::new(bardo.clone(), window, cx));
        subscriptions.push(cx.subscribe(&graphics, |this, _, _: &GraphicsEdited, cx| {
            if matches!(this.notice, Some(Notice::Saved)) && this.changed(cx) {
                this.notice = None;
            }
            cx.notify();
        }));
        let default_style = cx.new(|_| StyleUsePanel::new(bardo.clone()));
        // A style's suggested settings were saved to the channel (#390):
        // the form shows them, and keeps every other edit not saved yet.
        subscriptions.push(cx.subscribe_in(
            &default_style,
            window,
            |this, _, _: &SuggestionsApplied, window, cx| this.show_applied(window, cx),
        ));
        let mut screen = Self {
            list_keys: crate::parts::list_focus(cx),
            leaving: Leaving::new(cx),
            bardo,
            channels,
            load_failed,
            editing: None,
            default_style,
            name,
            niche,
            themes,
            aesthetic_notes,
            language,
            country,
            persona,
            clip_model: None,
            take_model: None,
            picture_model: None,
            text_model: None,
            checker: None,
            reviews: ReviewSwitches::default(),
            research_depth: None,
            caption_style,
            caption_highlight,
            thumbnail_look,
            finish,
            format,
            production,
            style,
            clip_fit,
            clip_drafts,
            stretch_limit,
            transition,
            transition_length,
            motion,
            motion_strength,
            motion_depth,
            graphics,
            field_errors: Vec::new(),
            notice: None,
            moving: None,
            form_scroll: ScrollHandle::new(),
            pristine: ChannelDraft::default(),
            filled: None,
            project: None,
            picked: false,
            opened: Vec::new(),
            refused: None,
            _subscriptions: subscriptions,
        };
        screen.project = screen.open_project(cx);
        screen.relabel(window, cx);
        screen.open_used_last(window, cx);
        screen
    }

    fn open_project(&self, cx: &App) -> Option<ProjectId> {
        let project = self.bardo.read(cx).open_project().ok().flatten()?;
        Some(project.id)
    }

    /// Shows the channel used last, else the first one, else the form of a
    /// new one.
    fn open_used_last(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.bardo.read(cx).channel_used_last() {
            Some(id) if self.channels.iter().any(|channel| channel.id == id) => {
                self.edit(id, window, cx)
            }
            _ => self.start_new(window, cx),
        }
        self.picked = false;
    }

    /// An edit hides the "saved" notice, so it never describes unsaved
    /// edits.
    fn touched(&mut self, cx: &mut Context<Self>) {
        if matches!(self.notice, Some(Notice::Saved)) {
            self.notice = None;
        }
        cx.notify();
    }

    /// Editing a field hides its now-stale error, and the "saved" notice so
    /// it never describes unsaved edits.
    fn edited(&mut self, fields: &[ChannelFieldError], event: &InputEvent, cx: &mut Context<Self>) {
        if !matches!(event, InputEvent::Change) {
            return;
        }
        self.field_errors.retain(|error| !fields.contains(error));
        self.touched(cx);
    }

    /// Shows the default style of the channel being edited, as it is
    /// stored now; a choice not saved yet stays.
    fn show_default_style(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.editing.map(StyleTarget::Channel);
        self.default_style
            .update(cx, |panel, cx| panel.show(target, window, cx));
    }

    /// Shows the graphics of the channel being edited, as saved, or those a
    /// new one starts with.
    fn show_graphics(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let channel = self
            .editing
            .and_then(|id| self.channels.iter().find(|channel| channel.id == id));
        self.graphics.update(cx, |form, cx| {
            form.show_channel(
                channel.map(|channel| (channel.id, &channel.details)),
                window,
                cx,
            )
        });
        self.sample_graphics(cx);
    }

    /// The sample scene follows the form's language and format.
    fn sample_graphics(&mut self, cx: &mut Context<Self>) {
        let language = self.language.read(cx).selected_value().copied();
        let format = self.format.read(cx).selected_value().copied();
        self.graphics.update(cx, |form, cx| {
            form.sample_for(
                language.unwrap_or_default(),
                format.unwrap_or_default().aspect(),
                cx,
            )
        });
    }

    /// Re-applies every translated label the input states hold, after the
    /// interface language changes. Selections are kept.
    fn relabel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let untouched = !self.changed(cx);
        self.show_default_style(window, cx);
        self.graphics
            .update(cx, |form, cx| form.relabel(window, cx));
        let bardo = self.bardo.read(cx);
        let name = tr(bardo, Text::ChannelNamePlaceholder);
        let niche = tr(bardo, Text::ChannelNichePlaceholder);
        let themes = tr(bardo, Text::ChannelThemesPlaceholder);
        let aesthetic = tr(bardo, Text::ChannelAestheticNotesPlaceholder);
        let languages = language_choices(bardo);
        let countries = country_choices(bardo);
        let personas = persona_choices(bardo);
        let caption_styles = caption_style_choices(bardo);
        let caption_highlights = caption_highlight_choices(bardo);
        let thumbnail_looks = thumbnail_look_choices(bardo);
        let finishes = finish_choices(bardo);
        let transitions = transition_choices(bardo);
        let lengths = transition_length_choices(bardo);
        let formats = format_choices(bardo);
        let productions = production_choices(bardo);
        let styles = style_choices(bardo);
        let clip_fits = clip_fit_choices(bardo);
        let clip_drafts = clip_drafts_choices(bardo);
        let stretch_limits = stretch_limit_choices(bardo);
        let motions = motion_choices(bardo);
        let strengths = motion_strength_choices(bardo);
        let motion_depths = motion_depth_choices(bardo);

        self.name
            .update(cx, |input, cx| input.set_placeholder(name, window, cx));
        self.niche
            .update(cx, |input, cx| input.set_placeholder(niche, window, cx));
        self.themes
            .update(cx, |input, cx| input.set_placeholder(themes, window, cx));
        self.aesthetic_notes
            .update(cx, |input, cx| input.set_placeholder(aesthetic, window, cx));
        self.language.update(cx, |select, cx| {
            let selected = select.selected_value().copied();
            select.set_items(languages, window, cx);
            if let Some(value) = selected {
                select.set_selected_value(&value, window, cx);
            }
        });
        self.country.update(cx, |select, cx| {
            let selected = select.selected_value().copied();
            select.set_items(countries, window, cx);
            if let Some(value) = selected {
                select.set_selected_value(&value, window, cx);
            }
        });
        Self::set_persona_items(&self.persona, personas, window, cx);
        self.caption_style.update(cx, |select, cx| {
            let selected = select.selected_value().copied();
            select.set_items(caption_styles, window, cx);
            if let Some(value) = selected {
                select.set_selected_value(&value, window, cx);
            }
        });
        self.caption_highlight.update(cx, |select, cx| {
            let selected = select.selected_value().copied();
            select.set_items(caption_highlights, window, cx);
            if let Some(value) = selected {
                select.set_selected_value(&value, window, cx);
            }
        });
        self.thumbnail_look.update(cx, |select, cx| {
            let selected = select.selected_value().copied();
            select.set_items(thumbnail_looks, window, cx);
            if let Some(value) = selected {
                select.set_selected_value(&value, window, cx);
            }
        });
        self.finish.update(cx, |select, cx| {
            let selected = select.selected_value().copied();
            select.set_items(finishes, window, cx);
            if let Some(value) = selected {
                select.set_selected_value(&value, window, cx);
            }
        });
        self.format.update(cx, |select, cx| {
            let selected = select.selected_value().copied();
            select.set_items(formats, window, cx);
            if let Some(value) = selected {
                select.set_selected_value(&value, window, cx);
            }
        });
        self.production.update(cx, |select, cx| {
            let selected = select.selected_value().copied();
            select.set_items(productions, window, cx);
            if let Some(value) = selected {
                select.set_selected_value(&value, window, cx);
            }
        });
        self.style.update(cx, |select, cx| {
            let selected = select.selected_value().copied();
            select.set_items(styles, window, cx);
            if let Some(value) = selected {
                select.set_selected_value(&value, window, cx);
            }
        });
        self.clip_fit.update(cx, |select, cx| {
            let selected = select.selected_value().copied();
            select.set_items(clip_fits, window, cx);
            if let Some(value) = selected {
                select.set_selected_value(&value, window, cx);
            }
        });
        self.clip_drafts.update(cx, |select, cx| {
            let selected = select.selected_value().copied();
            select.set_items(clip_drafts, window, cx);
            if let Some(value) = selected {
                select.set_selected_value(&value, window, cx);
            }
        });
        self.stretch_limit.update(cx, |select, cx| {
            let selected = select.selected_value().copied();
            select.set_items(stretch_limits, window, cx);
            if let Some(value) = selected {
                select.set_selected_value(&value, window, cx);
            }
        });
        self.transition.update(cx, |select, cx| {
            let selected = select.selected_value().copied();
            select.set_items(transitions, window, cx);
            if let Some(value) = selected {
                select.set_selected_value(&value, window, cx);
            }
        });
        self.transition_length.update(cx, |select, cx| {
            let selected = select.selected_value().copied();
            select.set_items(lengths, window, cx);
            if let Some(value) = selected {
                select.set_selected_value(&value, window, cx);
            }
        });
        self.motion.update(cx, |select, cx| {
            let selected = select.selected_value().copied();
            select.set_items(motions, window, cx);
            if let Some(value) = selected {
                select.set_selected_value(&value, window, cx);
            }
        });
        self.motion_strength.update(cx, |select, cx| {
            let selected = select.selected_value().copied();
            select.set_items(strengths, window, cx);
            if let Some(value) = selected {
                select.set_selected_value(&value, window, cx);
            }
        });
        self.motion_depth.update(cx, |select, cx| {
            let selected = select.selected_value().copied();
            select.set_items(motion_depths, window, cx);
            if let Some(value) = selected {
                select.set_selected_value(&value, window, cx);
            }
        });
        // A model no longer offered (its provider's key removed meanwhile)
        // goes back to the default, as a select dropped it before (#329).
        let bardo = self.bardo.read(cx);
        let (clips, takes) = (bardo.clip_models(), bardo.take_models());
        self.clip_model = self
            .clip_model
            .take()
            .filter(|model| clips.iter().any(|offered| offered.id == *model));
        self.take_model = self
            .take_model
            .take()
            .filter(|model| takes.iter().any(|offered| offered.id == *model));
        if untouched {
            // What is no longer offered left by itself: no edit to save.
            self.pristine = self.draft(cx);
        }
        cx.notify();
    }

    /// Re-reads the open project's channels (another project may have
    /// opened) and the persona choices. The channel on the form stays while
    /// the user picked it or edits it; one that is gone, or was changed
    /// elsewhere, gives way to what is saved.
    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.open_project(cx);
        if std::mem::replace(&mut self.project, project) != project {
            self.picked = false;
        }
        match self.bardo.read(cx).channels() {
            Ok(channels) => {
                self.channels = channels;
                self.load_failed = false;
            }
            Err(_) => self.load_failed = true,
        }
        let untouched = !self.changed(cx) && !self.default_style.read(cx).dirty();
        self.reload_personas(window, cx);
        self.show_default_style(window, cx);
        self.graphics.update(cx, |form, cx| form.recount(cx));
        let stored = self.editing.map(|id| {
            let channel = self.channels.iter().find(|channel| channel.id == id);
            channel.map(|channel| (id, channel.details.clone()))
        });
        match stored {
            Some(None) => {
                let moved = match &self.notice {
                    Some(Notice::Moved(text)) => Some(Notice::Moved(text.clone())),
                    _ => None,
                };
                self.open_used_last(window, cx);
                self.notice = moved;
            }
            _ if !untouched => {}
            None if !self.picked => self.open_used_last(window, cx),
            Some(Some((id, _)))
                if !self.picked && self.bardo.read(cx).channel_used_last() != Some(id) =>
            {
                self.open_used_last(window, cx)
            }
            // Changed elsewhere: an imported settings file, a backup.
            Some(Some((id, stored))) if self.filled.as_ref() != Some(&stored) => {
                let picked = self.picked;
                self.edit(id, window, cx);
                self.picked = picked;
            }
            _ => {}
        }
        cx.notify();
    }

    /// Opens Move to another project for the channel being edited, with
    /// what stops it or the projects it can go to.
    fn open_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.editing else {
            return;
        };
        self.picked = true;
        let bardo = self.bardo.read(cx);
        let own = self
            .channels
            .iter()
            .find(|channel| channel.id == id)
            .map(|channel| channel.project);
        let blocks = match bardo.move_channel_blocks(id) {
            Ok(blocks) => blocks,
            Err(error) => {
                self.moving = Some(Moving {
                    blocks: Vec::new(),
                    target: None,
                    error: Some(error.message()),
                });
                cx.notify();
                return;
            }
        };
        let others: Vec<Choice<ProjectId>> = bardo
            .projects()
            .unwrap_or_default()
            .into_iter()
            .filter(|project| project.is_active() && Some(project.id) != own)
            .map(|project| Choice {
                value: project.id,
                title: SharedString::from(project.name().to_owned()),
            })
            .collect();
        let target = (!others.is_empty() && blocks.is_empty()).then(|| {
            cx.new(|cx| {
                SelectState::new(
                    SearchableVec::new(others),
                    Some(IndexPath::new(0)),
                    window,
                    cx,
                )
                .searchable(true)
            })
        });
        self.moving = Some(Moving {
            blocks,
            target,
            error: None,
        });
        cx.notify();
    }

    fn confirm_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.editing else {
            return;
        };
        let Some(target) = self
            .moving
            .as_ref()
            .and_then(|moving| moving.target.as_ref())
            .and_then(|target| target.read(cx).selected_value().copied())
        else {
            return;
        };
        let bardo = self.bardo.read(cx);
        match bardo.move_channel(id, target) {
            Ok(()) => {
                let channel = self
                    .channels
                    .iter()
                    .find(|channel| channel.id == id)
                    .map(|channel| channel.details.name().to_owned())
                    .unwrap_or_default();
                let project = bardo
                    .projects()
                    .unwrap_or_default()
                    .into_iter()
                    .find(|project| project.id == target)
                    .map(|project| project.name().to_owned())
                    .unwrap_or_default();
                let text = bardo.text_with(
                    Text::MoveChannelDone,
                    &[("channel", &channel), ("project", &project)],
                );
                self.moving = None;
                self.notice = Some(Notice::Moved(SharedString::from(text)));
                self.reload(window, cx);
            }
            Err(bardo_app::ProjectError::MoveBlocked(blocks)) => {
                self.moving = Some(Moving {
                    blocks,
                    target: None,
                    error: None,
                });
                cx.notify();
            }
            Err(error) => {
                if let Some(moving) = &mut self.moving {
                    moving.error = Some(error.message());
                }
                cx.notify();
            }
        }
    }

    /// The project of the channel being edited, under the form's heading,
    /// and *Move to another project* once the channel's menu opened it.
    fn render_project(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let id = self.editing?;
        let channel = self.channels.iter().find(|channel| channel.id == id)?;
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let project = bardo
            .projects()
            .unwrap_or_default()
            .into_iter()
            .find(|project| project.id == channel.project)?;
        let name = project.name().to_owned();
        let line = h_flex()
            .gap_2()
            .items_center()
            .child(kit::project_swatch(project.details.color(), 10.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_body()
                    .truncate()
                    .child(SharedString::from(
                        bardo.text_with(Text::ChannelProjectLabel, &[("project", &name)]),
                    )),
            );
        let panel = self.moving.as_ref().map(|moving| {
            let channel_name = channel.details.name().to_owned();
            let mut body = v_flex()
                .gap_3()
                .child(div().text_body().font_semibold().child(SharedString::from(
                    bardo.text_with(Text::MoveChannelTitle, &[("channel", &channel_name)]),
                )));
            if !moving.blocks.is_empty() {
                body = body.child(
                    // Its reasons under its sentence, inside it (#880).
                    kit::notice_listing(
                        Tone::Warning,
                        tr(bardo, Text::MoveChannelBlocked),
                        (moving.blocks.iter())
                            .map(|block| tr(bardo, Text::MoveChannelBlock(*block))),
                        cx,
                    ),
                );
            } else if let Some(target) = &moving.target {
                body = body
                    .child(
                        div()
                            .text_caption()
                            .text_color(theme.muted_foreground)
                            .child(tr(bardo, Text::MoveChannelHint)),
                    )
                    .child(kit::field(
                        tr(bardo, Text::MoveChannelTarget),
                        None,
                        kit::select(target)
                            .search_placeholder(tr(bardo, Text::SelectSearch))
                            .into_any_element(),
                        None,
                    ));
            } else if moving.error.is_none() {
                body = body.child(
                    div()
                        .text_body()
                        .text_color(theme.muted_foreground)
                        .child(tr(bardo, Text::MoveChannelNoOther)),
                );
            }
            if let Some(error) = moving.error {
                body = body.child(kit::said(Tone::Danger, error, bardo, cx));
            }
            body.child(
                kit::buttons()
                    .child(kit::line_start(
                        kit::button(
                            "move-channel-cancel",
                            tr(bardo, Text::ProjectFormCancel),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.moving = None;
                                cx.notify();
                            },
                        )),
                    ))
                    .when(moving.target.is_some(), |row| {
                        row.child(
                            kit::button(
                                "move-channel-confirm",
                                tr(bardo, Text::MoveChannelConfirm),
                                kit::Lead::Decision,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| this.confirm_move(window, cx),
                            )),
                        )
                    }),
            )
        });
        Some(
            kit::card(cx)
                .p_4()
                .gap_3()
                .child(line)
                .children(panel)
                .into_any_element(),
        )
    }

    /// Re-reads the persona choices; personas may have been created or
    /// renamed on the personas screen.
    pub fn reload_personas(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let untouched = !self.changed(cx);
        let personas = persona_choices(self.bardo.read(cx));
        Self::set_persona_items(&self.persona, personas, window, cx);
        if untouched {
            // A narrator deleted meanwhile left by itself.
            self.pristine = self.draft(cx);
        }
        cx.notify();
    }

    /// Replaces the choices and keeps the selection, falling back to "none"
    /// when the selected persona is gone.
    fn set_persona_items(
        select: &ChoiceSelect<Option<PersonaId>>,
        personas: SearchableVec<Choice<Option<PersonaId>>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        select.update(cx, |select, cx| {
            let selected = select.selected_value().copied().flatten();
            select.set_items(personas, window, cx);
            select.set_selected_value(&selected, window, cx);
            if select.selected_value().is_none() {
                select.set_selected_value(&None, window, cx);
            }
        });
    }

    fn fill(&mut self, draft: &ChannelDraft, window: &mut Window, cx: &mut Context<Self>) {
        let themes = draft.themes.join("\n");
        self.name.update(cx, |input, cx| {
            input.set_value(draft.name.clone(), window, cx)
        });
        self.niche.update(cx, |input, cx| {
            input.set_value(draft.niche.clone(), window, cx)
        });
        self.themes
            .update(cx, |input, cx| input.set_value(themes, window, cx));
        self.aesthetic_notes.update(cx, |input, cx| {
            input.set_value(draft.aesthetic_notes.clone(), window, cx)
        });
        self.language.update(cx, |select, cx| {
            select.set_selected_value(&draft.language, window, cx)
        });
        self.country.update(cx, |select, cx| {
            select.set_selected_value(&draft.country, window, cx)
        });
        self.persona.update(cx, |select, cx| {
            select.set_selected_value(&draft.default_persona, window, cx)
        });
        // A model its provider retired shows as the one that took its
        // place; a model no longer offered shows as the default, and saving
        // keeps the form's choice.
        let bardo = self.bardo.read(cx);
        self.clip_model = draft
            .clip_model
            .as_ref()
            .map(|model| bardo.clip_model_now(model))
            .filter(|model| {
                bardo
                    .clip_models()
                    .iter()
                    .any(|offered| offered.id == *model)
            });
        self.research_depth = draft.research_depth;
        self.take_model = draft.take_model.clone().filter(|model| {
            bardo
                .take_models()
                .iter()
                .any(|offered| offered.id == *model)
        });
        // As the clip model: a retired picture model shows as the one that
        // took its place, and one nobody offers as the default.
        self.picture_model = draft
            .picture_model
            .as_ref()
            .and_then(|model| bardo.picture_model_now(model));
        self.text_model = draft
            .text_model
            .as_ref()
            .map(|model| bardo.text_model_now(model))
            .filter(|model| bardo.offers_text_model(model));
        self.reviews = draft.reviews;
        self.checker = draft
            .checker
            .as_ref()
            .map(|checker| bardo.checker_now(checker))
            .filter(|checker| bardo.offers_checker(checker));
        self.caption_style.update(cx, |select, cx| {
            select.set_selected_value(&draft.caption_style, window, cx)
        });
        self.caption_highlight.update(cx, |select, cx| {
            select.set_selected_value(&draft.caption_highlight, window, cx)
        });
        self.thumbnail_look.update(cx, |select, cx| {
            select.set_selected_value(&draft.thumbnail_look, window, cx)
        });
        self.finish.update(cx, |select, cx| {
            select.set_selected_value(&draft.finish, window, cx)
        });
        self.format.update(cx, |select, cx| {
            select.set_selected_value(&draft.format, window, cx)
        });
        self.production.update(cx, |select, cx| {
            select.set_selected_value(&draft.production, window, cx)
        });
        self.style.update(cx, |select, cx| {
            select.set_selected_value(&draft.style, window, cx)
        });
        self.clip_fit.update(cx, |select, cx| {
            select.set_selected_value(&draft.clip_fit, window, cx)
        });
        self.clip_drafts.update(cx, |select, cx| {
            select.set_selected_value(&draft.clip_drafts, window, cx)
        });
        // A limit between two of the menu's (from a settings file) shows
        // as the nearest one.
        let limit = StretchLimit::choices()
            .min_by_key(|choice| choice.percent().abs_diff(draft.stretch_limit.percent()))
            .unwrap_or_default();
        self.stretch_limit.update(cx, |select, cx| {
            select.set_selected_value(&limit, window, cx)
        });
        self.transition.update(cx, |select, cx| {
            select.set_selected_value(&draft.transition.kind, window, cx)
        });
        self.transition_length.update(cx, |select, cx| {
            select.set_selected_value(&draft.transition.frames(), window, cx)
        });
        self.motion.update(cx, |select, cx| {
            select.set_selected_value(&draft.motion.pattern, window, cx)
        });
        self.motion_strength.update(cx, |select, cx| {
            select.set_selected_value(&draft.motion.strength, window, cx)
        });
        self.motion_depth.update(cx, |select, cx| {
            select.set_selected_value(&draft.motion.depth, window, cx)
        });
        self.show_graphics(window, cx);
        self.pristine = self.draft(cx);
    }

    /// Shows on the form the settings a style's suggestions wrote to the
    /// channel being edited: format, captions, spoken word, transition,
    /// motion and graphics. The form's other fields keep what was typed.
    fn show_applied(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.editing else {
            return;
        };
        let Ok(channels) = self.bardo.read(cx).channels() else {
            return;
        };
        let Some(details) = channels
            .iter()
            .find(|channel| channel.id == id)
            .map(|channel| channel.details.clone())
        else {
            return;
        };
        let details = &details;
        let (format, style, highlight) = (
            details.format(),
            details.caption_style(),
            details.caption_highlight(),
        );
        let (transition, motion) = (details.transition(), details.motion());
        self.format.update(cx, |select, cx| {
            select.set_selected_value(&format, window, cx)
        });
        self.caption_style.update(cx, |select, cx| {
            select.set_selected_value(&style, window, cx)
        });
        self.caption_highlight.update(cx, |select, cx| {
            select.set_selected_value(&highlight, window, cx)
        });
        self.transition.update(cx, |select, cx| {
            select.set_selected_value(&transition.kind, window, cx)
        });
        self.transition_length.update(cx, |select, cx| {
            select.set_selected_value(&transition.frames(), window, cx)
        });
        self.motion.update(cx, |select, cx| {
            select.set_selected_value(&motion.pattern, window, cx)
        });
        self.motion_strength.update(cx, |select, cx| {
            select.set_selected_value(&motion.strength, window, cx)
        });
        self.motion_depth.update(cx, |select, cx| {
            select.set_selected_value(&motion.depth, window, cx)
        });
        // They are saved: no edit of the user's.
        let now = self.draft(cx);
        self.pristine.format = now.format;
        self.pristine.caption_style = now.caption_style;
        self.pristine.caption_highlight = now.caption_highlight;
        self.pristine.transition = now.transition;
        self.pristine.motion = now.motion;
        self.filled = Some(details.clone());
        // The list shows the stored channel.
        let before = self
            .channels
            .iter()
            .find(|channel| channel.id == id)
            .map(|channel| channel.details.graphics());
        self.channels = channels;
        // Graphics typed and not saved stay while the style wrote none.
        if before != Some(details.graphics()) {
            let graphics = details.graphics();
            self.graphics
                .update(cx, |form, cx| form.take_graphics(graphics, window, cx));
            self.pristine.graphics = Some(details.graphics());
        }
        self.sample_graphics(cx);
        cx.notify();
    }

    fn draft(&self, cx: &App) -> ChannelDraft {
        ChannelDraft {
            // None while a colour is not written as one: `save` refuses it.
            graphics: self.graphics.read(cx).graphics(cx),
            propose_composed: Some(self.graphics.read(cx).propose_composed()),
            propose_custom: Some(self.graphics.read(cx).propose_custom()),
            name: self.name.read(cx).value().to_string(),
            niche: self.niche.read(cx).value().to_string(),
            themes: self
                .themes
                .read(cx)
                .value()
                .lines()
                .map(str::to_owned)
                .collect(),
            aesthetic_notes: self.aesthetic_notes.read(cx).value().to_string(),
            language: self
                .language
                .read(cx)
                .selected_value()
                .copied()
                .unwrap_or_default(),
            country: self
                .country
                .read(cx)
                .selected_value()
                .copied()
                .unwrap_or_default(),
            default_persona: self.persona.read(cx).selected_value().copied().flatten(),
            clip_model: self.clip_model.clone(),
            take_model: self.take_model.clone(),
            picture_model: self.picture_model.clone(),
            text_model: self.text_model.clone(),
            checker: self.checker.clone(),
            reviews: self.reviews,
            caption_style: self
                .caption_style
                .read(cx)
                .selected_value()
                .copied()
                .unwrap_or_default(),
            caption_highlight: self
                .caption_highlight
                .read(cx)
                .selected_value()
                .copied()
                .unwrap_or_default(),
            thumbnail_look: self
                .thumbnail_look
                .read(cx)
                .selected_value()
                .copied()
                .unwrap_or_default(),
            finish: self
                .finish
                .read(cx)
                .selected_value()
                .copied()
                .unwrap_or_default(),
            format: self
                .format
                .read(cx)
                .selected_value()
                .copied()
                .unwrap_or_default(),
            transition: Transition::new(
                self.transition
                    .read(cx)
                    .selected_value()
                    .copied()
                    .unwrap_or_default(),
                self.transition_length
                    .read(cx)
                    .selected_value()
                    .copied()
                    .unwrap_or(Transition::DEFAULT_FRAMES),
            ),
            motion: MotionDefault::new(
                self.motion
                    .read(cx)
                    .selected_value()
                    .copied()
                    .unwrap_or_default(),
                self.motion_strength
                    .read(cx)
                    .selected_value()
                    .copied()
                    .unwrap_or_default(),
            )
            .with_depth(
                self.motion_depth
                    .read(cx)
                    .selected_value()
                    .copied()
                    .unwrap_or_default(),
            ),
            production: self
                .production
                .read(cx)
                .selected_value()
                .copied()
                .unwrap_or_default(),
            style: self
                .style
                .read(cx)
                .selected_value()
                .copied()
                .unwrap_or_default(),
            clip_fit: self
                .clip_fit
                .read(cx)
                .selected_value()
                .copied()
                .unwrap_or_default(),
            clip_drafts: self
                .clip_drafts
                .read(cx)
                .selected_value()
                .copied()
                .unwrap_or_default(),
            stretch_limit: self
                .stretch_limit
                .read(cx)
                .selected_value()
                .copied()
                .unwrap_or_default(),
            research_depth: self.research_depth,
        }
    }

    /// The form of a new channel, its name ready to type: what an empty
    /// place's *Create a channel* opens (#869). One half typed stays.
    pub fn begin_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.is_some() {
            leaving::ask(self, None, Self::open_new, window, cx);
        } else {
            self.picked = true;
            self.name.update(cx, |name, cx| name.focus(window, cx));
        }
    }

    fn open_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_new(window, cx);
        self.name.update(cx, |name, cx| name.focus(window, cx));
    }

    /// What the form of a new channel has for its name.
    #[cfg(test)]
    pub fn name_of_new(&self, cx: &App) -> String {
        assert_eq!(self.editing, None);
        self.name.read(cx).value().to_string()
    }

    fn start_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = None;
        self.filled = None;
        self.picked = true;
        self.opened.clear();
        self.form_scroll.set_offset(point(px(0.), px(0.)));
        self.field_errors.clear();
        self.notice = None;
        self.moving = None;
        self.fill(&ChannelDraft::default(), window, cx);
        self.show_default_style(window, cx);
        cx.notify();
    }

    /// Shows `id`, for a refusal about it, asking first where that would
    /// drop what was typed in another.
    pub fn show(&mut self, id: ChannelId, window: &mut Window, cx: &mut Context<Self>) {
        let channel = self.channels.iter().find(|channel| channel.id == id);
        let name = channel.map(|channel| channel.details.name().to_owned());
        if let Some(name) = name.filter(|_| self.editing != Some(id)) {
            leaving::open(self, id, name.into(), window, cx);
        }
    }

    fn edit(&mut self, id: ChannelId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(channel) = self.channels.iter().find(|c| c.id == id) else {
            return;
        };
        let draft = ChannelDraft::from(&channel.details);
        self.filled = Some(channel.details.clone());
        if self.editing.replace(id) != Some(id) {
            self.form_scroll.set_offset(Default::default());
        }
        self.picked = true;
        self.field_errors.clear();
        self.notice = None;
        self.moving = None;
        self.fill(&draft, window, cx);
        // Picking a channel starts from what is saved, as the form does.
        self.default_style
            .update(cx, |panel, cx| panel.show(None, window, cx));
        self.show_default_style(window, cx);
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.draft(cx);
        if draft.graphics.is_none() {
            self.notice = Some(Notice::Error(Text::GraphicsColourInvalid));
            self.refuse(Extra::Graphics);
            self.graphics
                .update(cx, |form, cx| form.show_wrong_colour(cx));
            leaving::refused(self, window, cx);
            cx.notify();
            return;
        }
        let bardo = self.bardo.read(cx);
        let result = match self.editing {
            Some(id) => bardo.update_channel(id, draft),
            None => bardo.create_channel(draft),
        };
        match result {
            Ok(saved) => {
                // The list is re-read so it shows the stored order and values.
                match self.bardo.read(cx).channels() {
                    Ok(channels) => {
                        self.channels = channels;
                        self.load_failed = false;
                    }
                    Err(_) => self.load_failed = true,
                }
                self.editing = Some(saved.id);
                self.filled = Some(saved.details.clone());
                self.picked = true;
                self.field_errors.clear();
                // Show the normalized values (trimmed, deduplicated themes).
                self.fill(&ChannelDraft::from(&saved.details), window, cx);
                self.notice = Some(Notice::Saved);
                self.show_default_style(window, cx);
            }
            Err(error) => {
                self.show_error(&error);
                leaving::refused(self, window, cx);
            }
        }
        cx.notify();
    }

    /// Whether there are channels to show: the screen offers its tour only
    /// then.
    pub fn has_content(&self) -> bool {
        !self.load_failed && !self.channels.is_empty()
    }

    fn show_error(&mut self, error: &ChannelError) {
        self.field_errors = error.field_errors().to_vec();
        self.notice = error.form_message().map(Notice::Error);
        let wrong = |fields: &[ChannelFieldError]| {
            (self.field_errors.iter()).any(|error| fields.contains(error))
        };
        // The name and the niche stand over it.
        if !wrong(NAME_ERRORS)
            && !wrong(NICHE_ERRORS)
            && Extra::Look.errors().iter().any(|fields| wrong(fields))
        {
            self.refuse(Extra::Look);
        }
    }

    /// Opens the group that holds what *Save* was refused for and brings
    /// it into view: it may be far from the button.
    fn refuse(&mut self, extra: Extra) {
        if !self.opened.contains(&extra) {
            self.opened.push(extra);
        }
        self.refused = Some((extra, Rc::new(Cell::new(true))));
    }

    fn collection(&self, cx: &mut Context<Self>) -> Collection {
        let mut collection = Collection::new(CollectionKind::List, "channel-list");
        let tiles: Vec<Tile> = self
            .channels
            .iter()
            .enumerate()
            .map(|(ix, channel)| {
                let id = channel.id;
                let details = &channel.details;
                let named = SharedString::from(details.name().to_owned());
                let bardo = self.bardo.read(cx);
                let mut summary = vec![tr(bardo, Text::CountryName(details.country())).to_string()];
                if !details.niche().is_empty() {
                    summary.insert(0, details.niche().to_owned());
                }
                let mut tile = Tile::new(
                    ("channel", ix),
                    Rc::new(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        leaving::open(this, id, named.clone(), window, cx)
                    })),
                );
                tile.selected = self.editing == Some(id);
                tile.title = Some(SharedString::from(details.name().to_owned()));
                tile.text = Some(SharedString::from(summary.join(" · ")));
                tile
            })
            .collect();
        let bardo = self.bardo.read(cx);
        if self.load_failed {
            collection.empty = Some(
                kit::notice(Tone::Danger, tr(bardo, Text::ChannelsNotLoaded), cx)
                    .into_any_element(),
            );
        } else if tiles.is_empty() {
            let empty = if empties::must_open_project(bardo) {
                empties::no_project(bardo, Destination::Channels, Text::ChannelsNoProject)
            } else {
                // The form of the first one is open already.
                EmptyState::new(
                    icons::destination(Destination::Channels),
                    tr(bardo, Text::EmptyNoChannel),
                )
                .why(tr(bardo, Text::ChannelsEmpty))
            };
            collection.empty = Some(kit::empty_state(empty, cx).into_any_element());
        }
        if !self.load_failed {
            collection.tiles = tiles;
        }
        collection.open_by_key(&self.list_keys, self.bardo.read(cx));
        collection
    }

    /// The clip and take model pickers (#329): provider, model, version
    /// and variant, the default first.
    fn model_pickers(&self, cx: &mut Context<Self>) -> (AnyElement, AnyElement) {
        let screen = cx.entity().downgrade();
        let pick = |take: bool| -> OnModel {
            let screen = screen.clone();
            Rc::new(move |model, _, cx| {
                let _ = screen.update(cx, |this, cx| {
                    if take {
                        this.take_model = model;
                    } else {
                        this.clip_model = model;
                    }
                    this.touched(cx);
                });
            })
        };
        let bardo = self.bardo.read(cx);
        let clips: Vec<(ClipModelRef, ModelName)> = bardo
            .clip_models()
            .into_iter()
            .map(|model| (model.id, model.name))
            .collect();
        let takes: Vec<(ClipModelRef, ModelName)> = bardo
            .take_models()
            .into_iter()
            .map(|model| (model.id, model.name))
            .collect();
        let picker = |id: &'static str,
                      models: Vec<(ClipModelRef, ModelName)>,
                      value: Option<ClipModelRef>,
                      on_pick: OnModel| {
            // The first model is the provider's default.
            let default = models.first().map(|(id, _)| id.clone());
            ModelPicker::new(id, models, value, on_pick)
                .follow(Text::ChannelClipModelDefault, default)
                .render(bardo, cx)
        };
        (
            picker(
                "channel-clip-model",
                clips,
                self.clip_model.clone(),
                pick(false),
            ),
            picker(
                "channel-take-model",
                takes,
                self.take_model.clone(),
                pick(true),
            ),
        )
    }

    /// The channel's picture model (#573): the default in Settings, or
    /// one of the models whose provider's key is saved.
    fn picture_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let screen = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        let options = bardo.picture_options();
        let default = bardo
            .picture_model()
            .ok()
            .or_else(|| options.first().map(|option| option.model.id.clone()));
        let mut picker = crate::picture_picker::PicturePicker::new(
            "channel-picture-model",
            options,
            self.picture_model.clone(),
            Rc::new(move |model, _, cx| {
                let _ = screen.update(cx, |this, cx| {
                    this.picture_model = model;
                    this.touched(cx);
                });
            }),
        );
        if let Some(default) = default {
            picker = picker.follow(Text::ChannelPictureModelDefault, default);
        }
        picker.render(bardo)
    }

    /// The channel's text model (#607): the default in Settings, or one of
    /// the models that can write now.
    fn text_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let screen = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        crate::priced_picker::text_model_picker(
            bardo,
            "channel-text-model",
            bardo.text_options(),
            self.text_model.clone(),
            (
                Text::ChannelPictureModelDefault,
                &bardo.settings_text_model(),
            ),
            Rc::new(move |model, _, cx| {
                let _ = screen.update(cx, |this, cx| {
                    this.text_model = model;
                    this.touched(cx);
                });
            }),
        )
    }

    /// Who does the channel's AI checks (#787): the default in Settings,
    /// whoever writes the channel, or a model of its own.
    /// With it, why who checks as the form stands could not check now.
    fn checker_picker(&self, cx: &mut Context<Self>) -> (AnyElement, Option<Text>) {
        let screen = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        let options = bardo.checker_options();
        let followed = bardo.settings_checker();
        let held = bardo
            .checker_held(self.checker.as_ref().unwrap_or(&followed), &options)
            .map(CheckerError::message);
        let writer = self
            .text_model
            .clone()
            .unwrap_or_else(|| bardo.settings_text_model());
        let picker = crate::priced_picker::checker_picker(
            bardo,
            "channel-checker",
            options,
            self.checker.clone(),
            Some((Text::ChannelPictureModelDefault, &followed)),
            &writer,
            Rc::new(move |checker, _, cx| {
                let _ = screen.update(cx, |this, cx| {
                    this.checker = checker;
                    this.touched(cx);
                });
            }),
        );
        (picker, held)
    }

    /// One tick for each AI review this Bardo does (#789): whether it runs
    /// by itself on the channel's videos.
    fn review_switches(&self, cx: &mut Context<Self>) -> AnyElement {
        let ticks: Vec<AnyElement> = ReviewKind::BUILT
            .into_iter()
            .map(|kind| {
                let turn = cx.listener(move |this, on: &bool, _, cx| {
                    this.reviews = this.reviews.with(kind, *on);
                    this.touched(cx);
                });
                kit::checkbox(
                    SharedString::from(format!("channel-review-{}", kind.code())),
                    tr(self.bardo.read(cx), Text::ReviewSwitchName(kind)),
                    self.reviews.is_on(kind),
                )
                .on_click(turn)
                .into_any_element()
            })
            .collect();
        v_flex().gap_1().children(ticks).into_any_element()
    }

    /// Whether the form holds something the saved channel does not:
    /// *Save* is on while it does.
    fn changed(&self, cx: &App) -> bool {
        self.draft(cx) != self.pristine
    }

    /// What the first required field left empty says; *Save* is off while
    /// there is one.
    fn missing(&self, cx: &App) -> Option<Text> {
        // Nothing typed here could be saved until a project is open.
        if self.editing.is_none() && empties::must_open_project(self.bardo.read(cx)) {
            return Some(Text::ChannelNeedsProject);
        }
        let nameless = self.name.read(cx).value().trim().is_empty();
        nameless.then_some(Text::ChannelFieldError(ChannelFieldError::NameRequired))
    }

    /// What *Save* can do now.
    fn bar(&self, cx: &App) -> SaveBar {
        SaveBar::of(MainSave::Save, self.missing(cx), self.changed(cx)).asking(self.leaving.asks())
    }

    /// How `extra` stands on the form: always open for a channel that
    /// exists; on a new one's it opens by its name, by a tour that lights
    /// it and by what is wrong in it.
    fn fold(&self, extra: Extra, cx: &mut Context<Self>) -> Option<Fold> {
        if self.editing.is_some() {
            return None;
        }
        let lit = self.bardo.read(cx).lit_anchor();
        let open = self.opened.contains(&extra)
            || extra
                .control()
                .is_some_and(|control| lit == Some(TourAnchor::Control(control)))
            || (extra.errors().iter())
                .any(|errors| self.field_errors.iter().any(|error| errors.contains(error)));
        Some(Fold {
            id: extra.id().into(),
            open,
            said: self.values(extra, cx),
            on_toggle: Rc::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
                match this.opened.iter().position(|opened| *opened == extra) {
                    Some(ix) => {
                        this.opened.remove(ix);
                    }
                    None => this.opened.push(extra),
                }
                cx.notify();
            })),
        })
    }

    /// The values `extra` holds now, in one line.
    fn values(&self, extra: Extra, cx: &App) -> SharedString {
        fn picked<T: Copy + PartialEq + 'static>(select: &ChoiceSelect<T>, cx: &App) -> Option<T> {
            select.read(cx).selected_value().copied()
        }
        let bardo = self.bardo.read(cx);
        let named = |field: Text, value: Option<Text>| {
            value.map(|value| (tr(bardo, field), tr(bardo, value)))
        };
        let typed = |field: Text, value: String| {
            let line = value.split_whitespace().collect::<Vec<_>>().join(" ");
            (!line.is_empty()).then(|| (tr(bardo, field), line.into()))
        };
        let values: Vec<Option<(SharedString, SharedString)>> = match extra {
            Extra::Look => vec![
                named(
                    Text::ChannelStyle,
                    picked(&self.style, cx).map(Text::VisualStyleName),
                ),
                typed(
                    Text::ChannelThemes,
                    (self.themes.read(cx).value().lines())
                        .map(str::trim)
                        .filter(|theme| !theme.is_empty())
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
                typed(
                    Text::ChannelAestheticNotes,
                    self.aesthetic_notes.read(cx).value().to_string(),
                ),
            ],
            Extra::Videos => vec![
                named(
                    Text::ChannelFormat,
                    picked(&self.format, cx).map(Text::VideoFormatName),
                ),
                named(
                    Text::ChannelProduction,
                    picked(&self.production, cx).map(Text::ProductionModeName),
                ),
            ],
            Extra::Production => {
                let text = (self.text_model.clone()).unwrap_or_else(|| bardo.settings_text_model());
                let pictures = bardo.picture_options();
                let picture = (self.picture_model.clone())
                    .or_else(|| bardo.picture_model().ok())
                    .and_then(|model| pictures.iter().find(|option| option.model.id == model))
                    .or(pictures.first())
                    .map(|option| option.model.name.to_string());
                let clips = bardo.clip_models();
                let clip = (clips.iter())
                    .find(|model| self.clip_model.as_ref() == Some(&model.id))
                    .or(clips.first())
                    .map(|model| model.name.to_string());
                vec![
                    typed(
                        Text::ChannelTextModel,
                        bardo_app::model_name(text.model()).to_owned(),
                    ),
                    picture.and_then(|name| typed(Text::ChannelPictureModel, name)),
                    clip.and_then(|name| typed(Text::ChannelClipModel, name)),
                    named(
                        Text::ChannelClipDrafts,
                        picked(&self.clip_drafts, cx).map(Text::ClipDraftsName),
                    ),
                    named(
                        Text::ChannelClipFit,
                        picked(&self.clip_fit, cx).map(Text::ClipFitName),
                    ),
                ]
            }
            Extra::Editing => vec![
                named(
                    Text::ChannelCaptionStyle,
                    picked(&self.caption_style, cx).map(Text::CaptionStyleName),
                ),
                named(
                    Text::ChannelCaptionHighlight,
                    picked(&self.caption_highlight, cx).map(Text::CaptionHighlightName),
                ),
                named(
                    Text::ChannelTransition,
                    picked(&self.transition, cx).map(Text::TransitionName),
                ),
                named(
                    Text::ChannelMotion,
                    picked(&self.motion, cx).map(|motion| match motion {
                        MotionPattern::None => Text::MotionNone,
                        MotionPattern::Varied => Text::MotionVaried,
                        MotionPattern::Same(kind) => Text::MotionName(kind),
                    }),
                ),
                named(
                    Text::ChannelThumbnailLook,
                    picked(&self.thumbnail_look, cx).map(Text::ThumbnailLookName),
                ),
                named(
                    Text::ChannelFinish,
                    picked(&self.finish, cx).map(Text::FinishName),
                ),
            ],
            Extra::Graphics => vec![Some((
                tr(bardo, Text::GraphicsStart),
                self.graphics.read(cx).start_name(cx),
            ))],
        };
        let values: Vec<String> = values
            .into_iter()
            .flatten()
            .map(|(field, value)| format!("{field}: {value}"))
            .collect();
        values.join(kit::SEPARATOR).into()
    }

    /// The channel as a form in groups, and the bar that keeps *Save* in
    /// sight.
    fn form(&self, window: &Window, cx: &mut Context<Self>) -> (Form, AnyElement) {
        let (clip_picker, take_picker) = self.model_pickers(cx);
        let picture_picker = self.picture_picker(cx);
        let text_picker = self.text_picker(cx);
        let (checker_picker, checker_held) = self.checker_picker(cx);
        let review_switches = self.review_switches(cx);
        let project = self.render_project(cx);
        let graphics = self.graphics.update(cx, |form, cx| {
            form.works_with(self.text_model.clone(), self.checker.clone());
            form.channel_group(window, cx)
        });
        let changed = self.changed(cx);
        let new = self.editing.is_none();
        let [look, videos, production, editing, drawn] = [
            Extra::Look,
            Extra::Videos,
            Extra::Production,
            Extra::Editing,
            Extra::Graphics,
        ]
        .map(|extra| self.fold(extra, cx));
        let stretches = self.clip_fit.read(cx).selected_value() == Some(&ClipFit::Stretch);
        let mode = self.production.read(cx).selected_value().copied();
        let screen = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        let error_for = |fields: &[ChannelFieldError]| -> Option<SharedString> {
            let error = self.field_errors.iter().find(|e| fields.contains(e))?;
            Some(tr(bardo, Text::ChannelFieldError(*error)))
        };
        // What explains a field shows under it while the field holds the
        // focus.
        let hint = |text: Text, section: GuideRef, focused: bool| {
            guide::hint(bardo, tr(bardo, text), section, focused)
        };
        // Money keeps its info mark: what a choice costs or saves.
        let info = |id: &'static str, text: Text, section: GuideRef| {
            guide::info(bardo, id, tr(bardo, text), section)
        };
        let on = |select: &dyn Fn(&Window, &App) -> bool| select(window, cx);
        let depth_choices =
            || std::iter::once(None).chain(ResearchDepth::ALL.into_iter().map(Some));
        let depth_picker = kit::choices(
            "channel-research-depth",
            depth_choices().map(|depth| match depth {
                Some(depth) => tr(bardo, Text::DossierDepthName(depth)),
                None => tr(bardo, Text::ChannelResearchDepthAsSettings),
            }),
            depth_choices().position(|depth| depth == self.research_depth),
            cx.listener(move |this, picked: &usize, _, cx| {
                if let Some(depth) = depth_choices().nth(*picked) {
                    this.research_depth = depth;
                    this.touched(cx);
                }
            }),
            cx,
        );

        let action = match self.editing {
            Some(_) => Text::SaveChannel,
            None => Text::CreateChannel,
        };
        let saved = self
            .editing
            .and_then(|id| self.channels.iter().find(|channel| channel.id == id));
        // The channel's own action: moving it to another project.
        let more = (self.editing.is_some() && self.moving.is_none()).then(|| More {
            back: None,
            id: "channel-more".into(),
            name: tr(bardo, Text::FormItemActions),
            items: vec![MoreItem::new(
                tr(bardo, Text::MoveChannel),
                None,
                move |window, cx| {
                    let _ = screen.update(cx, |this, cx| this.open_move(window, cx));
                },
            )],
        });
        let heading = FormHeading::of_record(
            self.editing
                .map(|_| saved.map_or("", |channel| channel.details.name())),
            &self.name.read(cx).value(),
            tr(bardo, Text::NewChannelTitle),
        )
        .more(more, None);
        let notice = self.notice.as_ref().and_then(|notice| {
            Some(match notice {
                // A menu's pick is an edit too.
                Notice::Saved if changed => return None,
                Notice::Saved => {
                    library::bar_said(Tone::Success, tr(bardo, Text::ChannelSaved), cx)
                }
                Notice::Error(text) => library::bar_refused(*text, bardo, cx),
                Notice::Moved(text) => library::bar_said(Tone::Success, text.clone(), cx),
            })
        });
        // What saving composes again shows beside *Save*, in sight however
        // far the form is scrolled.
        let notice = notice.or_else(|| {
            let line = self.graphics.read(cx).recomposed_line(cx)?;
            Some((BarSaid::Nothing, line.into_any_element()))
        });

        let name = FormField::new(tr(bardo, Text::ChannelName), kit::input(&self.name))
            .error(error_for(NAME_ERRORS))
            .wide();
        let niche = FormField::new(tr(bardo, Text::ChannelNiche), kit::input(&self.niche))
            .error(error_for(NICHE_ERRORS));
        let look_fields = [
            FormField::new(
                tr(bardo, Text::ChannelStyle),
                kit::select(&self.style).search_placeholder(tr(bardo, Text::ChannelStyle)),
            )
            .hint(hint(
                Text::ChannelStyleHint,
                guide::refs::CHANNELS_STYLE,
                on(&|window, cx| kit::holds_focus(&self.style, window, cx)),
            )),
            FormField::new(tr(bardo, Text::ChannelThemes), kit::text_area(&self.themes))
                .error(error_for(THEME_ERRORS))
                .hint(FieldHint::always(tr(bardo, Text::ChannelThemesHint))),
            FormField::new(
                tr(bardo, Text::ChannelAestheticNotes),
                kit::text_area(&self.aesthetic_notes),
            )
            .error(error_for(AESTHETIC_NOTES_ERRORS)),
        ];
        let market = [
            FormField::new(
                tr(bardo, Text::ChannelLanguage),
                kit::select(&self.language),
            ),
            FormField::new(
                tr(bardo, Text::ChannelCountry),
                kit::select(&self.country)
                    .search_placeholder(tr(bardo, Text::ChannelCountrySearch)),
            ),
            FormField::new(
                tr(bardo, Text::ChannelPersona),
                kit::select(&self.persona).search_placeholder(tr(bardo, Text::PersonasTitle)),
            )
            .hint(hint(
                Text::ChannelPersonaHint,
                guide::refs::CHANNELS_PERSONA,
                on(&|window, cx| kit::holds_focus(&self.persona, window, cx)),
            ))
            .anchor(TourAnchor::Control(Control::ChannelPersona)),
        ];
        let niche = niche.anchor(TourAnchor::Control(Control::ChannelNiche));
        let of_look = TourAnchor::Control(Control::ChannelLook);
        let of_market = TourAnchor::Control(Control::ChannelMarket);
        let reveal = |extra: Extra| {
            let refused = self.refused.as_ref();
            refused
                .filter(|(group, _)| *group == extra)
                .map(|(_, pending)| Rc::clone(pending))
        };
        // A new channel starts with what it needs (#871).
        let mut groups = if new {
            vec![
                FormGroup::unnamed().field(name).field(niche.wide()),
                FormGroup::new(tr(bardo, Text::FormGroupMarket))
                    .fields(market)
                    .anchor(of_market),
                FormGroup::new(tr(bardo, Text::FormGroupLookThemes))
                    .fields(look_fields)
                    .fold(look)
                    .reveal(reveal(Extra::Look))
                    .anchor(of_look),
            ]
        } else {
            vec![
                FormGroup::unnamed().field(name),
                FormGroup::new(tr(bardo, Text::FormGroupNicheLook))
                    .field(niche)
                    .fields(look_fields)
                    .reveal(reveal(Extra::Look))
                    .anchor(of_look),
                FormGroup::new(tr(bardo, Text::FormGroupMarket))
                    .fields(market)
                    .anchor(of_market),
            ]
        };
        groups.extend([
            FormGroup::new(tr(bardo, Text::FormGroupVideos))
                .field(
                    FormField::new(tr(bardo, Text::ChannelFormat), kit::select(&self.format)).hint(
                        hint(
                            Text::ChannelFormatHint,
                            guide::refs::CHANNELS_FORMAT,
                            on(&|window, cx| kit::holds_focus(&self.format, window, cx)),
                        ),
                    ),
                )
                .field(
                    FormField::new(
                        tr(bardo, Text::ChannelProduction),
                        kit::select(&self.production),
                    )
                    .info(info(
                        "channel-production-info",
                        Text::ChannelProductionHint,
                        guide::refs::CHANNELS_PRODUCTION,
                    ))
                    .hint(
                        mode.map(|mode| {
                            FieldHint::always(tr(bardo, Text::ProductionModeAbout(mode)))
                        }),
                    ),
                )
                .fold(videos)
                .anchor(TourAnchor::Control(Control::ChannelFormat)),
            {
                let mut group = FormGroup::new(tr(bardo, Text::FormGroupProduction))
                    .field(
                        FormField::new(tr(bardo, Text::ChannelTextModel), text_picker)
                            .info(info(
                                "channel-text-model-info",
                                Text::ChannelTextModelHint,
                                guide::refs::CHANNELS_DEFAULTS,
                            ))
                            .wide(),
                    )
                    .field(
                        FormField::new(tr(bardo, Text::CheckerLabel), checker_picker)
                            .info(info(
                                "channel-checker-info",
                                Text::CheckerAbout,
                                guide::refs::AI_CHECKS,
                            ))
                            .refused(checker_held, bardo)
                            .hint(FieldHint::always(tr(bardo, Text::CheckerHint)))
                            .wide(),
                    )
                    .field(
                        FormField::new(tr(bardo, Text::ReviewSwitchesLabel), review_switches)
                            .info(info(
                                "channel-reviews-info",
                                Text::ReviewSwitchesInfo,
                                guide::refs::AI_REVIEWS_BY_ITSELF,
                            ))
                            .hint(FieldHint::always(tr(bardo, Text::ReviewSwitchesHint)))
                            .wide(),
                    )
                    .field(
                        FormField::new(tr(bardo, Text::ChannelPictureModel), picture_picker)
                            .info(info(
                                "channel-picture-model-info",
                                Text::ChannelPictureModelHint,
                                guide::refs::CHANNELS_DEFAULTS,
                            ))
                            .wide(),
                    )
                    .field(
                        FormField::new(tr(bardo, Text::ChannelClipModel), clip_picker)
                            .info(info(
                                "channel-clip-model-info",
                                Text::ChannelClipModelHint,
                                guide::refs::CHANNELS_DEFAULTS,
                            ))
                            .wide(),
                    )
                    .field(
                        FormField::new(
                            tr(bardo, Text::ChannelClipDrafts),
                            kit::select(&self.clip_drafts),
                        )
                        .info(info(
                            "channel-clip-drafts-info",
                            Text::ChannelClipDraftsHint,
                            guide::refs::CHANNELS_CLIP_DRAFTS,
                        )),
                    )
                    .field(
                        FormField::new(
                            tr(bardo, Text::ChannelClipFit),
                            kit::select(&self.clip_fit),
                        )
                        .info(info(
                            "channel-clip-fit-info",
                            Text::ChannelClipFitHint,
                            guide::refs::CHANNELS_CLIP_FIT,
                        )),
                    );
                if stretches {
                    group = group.field(
                        FormField::new(
                            tr(bardo, Text::ChannelStretchLimit),
                            kit::select(&self.stretch_limit),
                        )
                        .info(info(
                            "channel-stretch-limit-info",
                            Text::ChannelStretchLimitHint,
                            guide::refs::CHANNELS_CLIP_FIT,
                        )),
                    );
                }
                group
                    .field(
                        FormField::new(tr(bardo, Text::ChannelTakeModel), take_picker)
                            .info(info(
                                "channel-take-model-info",
                                Text::ChannelTakeModelHint,
                                guide::refs::CHANNELS_DEFAULTS,
                            ))
                            .wide(),
                    )
                    .field(
                        FormField::new(tr(bardo, Text::ChannelResearchDepth), depth_picker)
                            .info(info(
                                "channel-research-depth-info",
                                Text::ChannelResearchDepthHint,
                                guide::refs::DOSSIER_RESEARCH_DEPTH,
                            ))
                            .wide(),
                    )
                    .fold(production)
                    .anchor(TourAnchor::Control(Control::ChannelDefaults))
            },
            FormGroup::new(tr(bardo, Text::FormGroupEditing))
                .fold(editing)
                .field(
                    FormField::new(
                        tr(bardo, Text::ChannelCaptionStyle),
                        kit::select(&self.caption_style),
                    )
                    .hint(hint(
                        Text::ChannelCaptionStyleHint,
                        guide::refs::CHANNELS_DEFAULTS,
                        on(&|window, cx| kit::holds_focus(&self.caption_style, window, cx)),
                    )),
                )
                .field(
                    FormField::new(
                        tr(bardo, Text::ChannelCaptionHighlight),
                        kit::select(&self.caption_highlight),
                    )
                    .hint(hint(
                        Text::ChannelCaptionHighlightHint,
                        guide::refs::CHANNELS_DEFAULTS,
                        on(&|window, cx| kit::holds_focus(&self.caption_highlight, window, cx)),
                    )),
                )
                .field(
                    FormField::new(
                        tr(bardo, Text::ChannelTransition),
                        kit::select(&self.transition),
                    )
                    .hint(hint(
                        Text::ChannelTransitionHint,
                        guide::refs::CHANNELS_DEFAULTS,
                        on(&|window, cx| kit::holds_focus(&self.transition, window, cx)),
                    )),
                )
                .field(FormField::new(
                    tr(bardo, Text::ChannelTransitionLength),
                    kit::select(&self.transition_length),
                ))
                .field(
                    FormField::new(tr(bardo, Text::ChannelMotion), kit::select(&self.motion)).hint(
                        hint(
                            Text::ChannelMotionHint,
                            guide::refs::CHANNELS_DEFAULTS,
                            on(&|window, cx| kit::holds_focus(&self.motion, window, cx)),
                        ),
                    ),
                )
                .field(FormField::new(
                    tr(bardo, Text::ChannelMotionStrength),
                    kit::select(&self.motion_strength),
                ))
                .field(
                    FormField::new(
                        tr(bardo, Text::ChannelMotionDepth),
                        kit::select(&self.motion_depth),
                    )
                    .hint(hint(
                        Text::ChannelMotionDepthHint,
                        guide::refs::CHANNELS_DEFAULTS,
                        on(&|window, cx| kit::holds_focus(&self.motion_depth, window, cx)),
                    )),
                )
                .field(
                    FormField::new(
                        tr(bardo, Text::ChannelThumbnailLook),
                        kit::select(&self.thumbnail_look),
                    )
                    .hint(hint(
                        Text::ChannelThumbnailLookHint,
                        guide::refs::CHANNELS_DEFAULTS,
                        on(&|window, cx| kit::holds_focus(&self.thumbnail_look, window, cx)),
                    )),
                )
                .field(
                    FormField::new(tr(bardo, Text::ChannelFinish), kit::select(&self.finish)).hint(
                        hint(
                            Text::ChannelFinishHint,
                            guide::refs::CHANNELS_FINISH,
                            on(&|window, cx| kit::holds_focus(&self.finish, window, cx)),
                        ),
                    ),
                ),
            graphics
                .fold(drawn)
                .anchor(TourAnchor::Control(Control::ChannelGraphics)),
        ]);

        let bar = self.bar(cx);
        let save = kit::Save {
            id: "save-channel",
            label: tr(bardo, action),
            bar,
            note: tr(bardo, bar.note(new)),
        };
        let bar = kit::record_bar(
            Vec::new(),
            save,
            notice,
            cx.listener(|this, _: &ClickEvent, window, cx| this.save(window, cx)),
            cx,
        )
        .into_any_element();
        (
            Form {
                heading: Some(heading),
                // The move to another project, while it is open.
                notices: project.into_iter().collect(),
                groups,
            },
            bar,
        )
    }
}

impl ChannelsScreen {
    /// The channel's default style (#383), in a card of its own with its
    /// own Save; a channel not created yet says to create it first.
    fn render_default_style(&self, cx: &mut Context<Self>) -> AnyElement {
        let card = kit::card(cx).w_full().p_4().gap_2();
        if self.editing.is_some() {
            return card.child(self.default_style.clone()).into_any_element();
        }
        let bardo = self.bardo.read(cx);
        card.child(
            div()
                .text_body()
                .font_semibold()
                .child(tr(bardo, Text::StyleUseChannelTitle)),
        )
        .child(
            div()
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .child(tr(bardo, Text::StyleUseNewChannel)),
        )
        .into_any_element()
    }
}

impl RecordForm for ChannelsScreen {
    type Record = ChannelId;

    fn leaving(&mut self) -> &mut Leaving<Self> {
        &mut self.leaving
    }

    fn asked(&self) -> &Leaving<Self> {
        &self.leaving
    }

    fn app(&self) -> &Entity<Bardo> {
        &self.bardo
    }

    fn on_form(&self) -> Option<ChannelId> {
        self.editing
    }

    fn unsaved(&self, cx: &App) -> bool {
        self.changed(cx) || self.default_style.read(cx).dirty()
    }

    fn save_held(&self, cx: &App) -> Option<Text> {
        if self.default_style.read(cx).dirty() {
            return Some(Text::LeavingElsewhere);
        }
        leaving::held(self.bar(cx))
    }

    fn save_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save(window, cx);
    }

    fn open_record(&mut self, record: ChannelId, window: &mut Window, cx: &mut Context<Self>) {
        self.edit(record, window, cx);
    }

    fn drop_words(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.default_style
            .update(cx, |panel, cx| panel.show(None, window, cx));
        self.start_new(window, cx);
    }

    fn to_fix(&self, cx: &App) -> Option<kit::LeadTo> {
        let style = self.default_style.read(cx);
        if style.dirty() {
            return style.to_save(cx);
        }
        self.refused(cx)
    }

    fn refused(&self, cx: &App) -> Option<kit::LeadTo> {
        if self.missing(cx) == Some(Text::ChannelNeedsProject) {
            return None;
        }
        let wrong = |fields: &[ChannelFieldError]| {
            (self.field_errors.iter()).any(|error| fields.contains(error))
        };
        if self.missing(cx).is_some() || wrong(NAME_ERRORS) {
            return Some(kit::LeadTo::field(&self.name, cx));
        }
        if wrong(NICHE_ERRORS) {
            return Some(kit::LeadTo::field(&self.niche, cx));
        }
        [
            (THEME_ERRORS, &self.themes),
            (AESTHETIC_NOTES_ERRORS, &self.aesthetic_notes),
        ]
        .into_iter()
        .find(|(errors, _)| wrong(errors))
        .map(|(_, field)| kit::LeadTo::field(field, cx))
        .or_else(|| self.graphics.read(cx).wrong_colour(cx))
    }
}

impl Render for ChannelsScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let collection = self.collection(cx);
        let (form, bar) = self.form(window, cx);
        let default_style = self.render_default_style(cx);
        let bardo = self.bardo.read(cx);
        let mut header = Header::place(bardo, Destination::Channels, cx);
        header.actions.push(Action::on(
            "new-channel",
            tr(bardo, Text::NewChannel),
            // Not over a new one's form, where the user is, nor over
            // edits it would throw away.
            kit::lead_if(
                self.editing.is_some() && !self.changed(cx),
                kit::Lead::Create,
            ),
            cx.listener(|this, _: &ClickEvent, window, cx| {
                leaving::ask(this, None, Self::open_new, window, cx)
            }),
        ));
        let mut parts = ScreenParts::new(header);
        parts.collection = Some(collection);
        let mut inspector =
            Inspector::of_form(form, vec![default_style], Some(bar)).second_from(VIDEOS);
        inspector.scroll = Some(self.form_scroll.clone());
        parts.inspector = Some(inspector);
        parts.scroll = Some(self.form_scroll.clone());
        parts.overlay = leaving::question(self, cx);
        layout::screen(parts, cx)
    }
}

#[cfg(test)]
mod form_tests;
