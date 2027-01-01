//! The style in use (#383): a channel's *Default style*, on the Channels
//! screen, and *Style for this video*, in a video's settings. One picker
//! holds the choice (follow the channel, no style, or one learned style)
//! and each section that has a switch shows its text and where it goes.
//! Nothing is saved until Save. Rules and storage live in `bardo_app`;
//! this file maps them to the screen. Nothing here is paid.

use bardo_app::bardo_domain::{
    ChannelId, LearnedStyle, LearnedStyleId, StyleInUse, StyleSection, StyleSwitches,
    VideoProjectId, VideoStyle, can_act,
};
use bardo_app::{Bardo, GuideRef, LookUse, SettingValue, Suggestions, Text, setting_label};
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IndexPath, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, EventEmitter, SharedString, Subscription, Window, div,
};

use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;

/// The name of a learned look (#387): the learned style's whose render
/// line it is, or a plain one when no style of the list has that line.
pub(crate) fn learned_look_name(bardo: &Bardo, style: Option<&str>) -> String {
    match style {
        Some(style) => bardo.text_with(Text::LearnedLookName, &[("style", style)]),
        None => bardo.text(Text::LearnedLookUnnamed).into_owned(),
    }
}

/// The name of the look a video is drawn in: a catalog style, the notes,
/// or the learned look of `learned`.
pub(crate) fn look_name(
    bardo: &Bardo,
    look: &bardo_app::bardo_domain::VideoLook,
    learned: Option<&str>,
) -> String {
    match look.choice() {
        Some(choice) => bardo.text(Text::VisualStyleName(choice)).into_owned(),
        None => learned_look_name(bardo, learned),
    }
}

/// How many followers the channel's card names before "and n more".
const FOLLOWERS_NAMED: usize = 5;

/// The style in use was saved: whoever shows it reads it again.
pub struct StyleUseChanged;

/// A style's suggested settings were written to the channel (#390): its
/// form shows them.
pub struct SuggestionsApplied;

/// The swatch before a suggested colour; none for any other setting.
pub fn value_swatch(value: SettingValue, cx: &App) -> Option<gpui_kit::Div> {
    match value {
        SettingValue::Colour(colour) => Some(kit::colour_mark(colour, cx)),
        SettingValue::Named(_) => None,
    }
}

/// Whose style in use the panel holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleTarget {
    Channel(ChannelId),
    Video(VideoProjectId),
}

/// One line of the picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    /// The channel's default, whatever it is at each step (videos only).
    Follow,
    /// No style: no default for a channel, none for a video.
    Nothing,
    Style(LearnedStyleId),
}

#[derive(Clone)]
struct PickChoice {
    value: Pick,
    title: SharedString,
}

impl SearchableListItem for PickChoice {
    type Value = Pick;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        kit::option_name(self.title())
    }

    fn value(&self) -> &Pick {
        &self.value
    }
}

type PickSelect = Entity<SelectState<SearchableVec<PickChoice>>>;

/// What the panel says after the last action.
#[derive(Clone, Copy)]
enum Notice {
    Saved,
    NowOwn,
    /// The suggested settings were applied (#390).
    Applied,
    /// The video follows its channel's cut settings again.
    Cleared,
    Error(Text),
}

/// The choice as the panel holds it: the picked line and, for a learned
/// style, its switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Choice {
    pick: Pick,
    switches: StyleSwitches,
}

pub struct StyleUsePanel {
    bardo: Entity<Bardo>,
    target: Option<StyleTarget>,
    /// The styles on offer, by name.
    styles: Vec<LearnedStyle>,
    /// The channel's default a video may follow.
    channel_default: Option<StyleInUse>,
    /// Whether the video has a channel to follow.
    has_channel: bool,
    /// The channel's videos in progress that follow its default.
    followers: Vec<String>,
    saved: Choice,
    draft: Choice,
    /// The video is a version in another language.
    version: bool,
    /// Why there is nothing to choose (an ad, a deleted video).
    unavailable: Option<Text>,
    /// A video's card opens on a summary; Change shows the rest.
    open: bool,
    select: Option<PickSelect>,
    notice: Option<Notice>,
    /// While the draft changes the learned look the target is drawn in
    /// (#387): the style whose look it leaves, or else takes, and what is
    /// drawn in that look.
    look_change: Option<(LearnedStyleId, LookUse)>,
    /// What *Apply* does with the suggestions of the style in effect
    /// (#390); `None` without a style.
    suggestions: Option<Suggestions>,
    /// The video holds captions, a transition or motion of its own.
    own_cut: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<StyleUseChanged> for StyleUsePanel {}
impl EventEmitter<SuggestionsApplied> for StyleUsePanel {}

impl StyleUsePanel {
    pub fn new(bardo: Entity<Bardo>) -> Self {
        let nothing = Choice {
            pick: Pick::Nothing,
            switches: StyleSwitches::none(),
        };
        Self {
            bardo,
            target: None,
            styles: Vec::new(),
            channel_default: None,
            has_channel: false,
            followers: Vec::new(),
            saved: nothing,
            draft: nothing,
            version: false,
            unavailable: None,
            open: false,
            select: None,
            notice: None,
            look_change: None,
            suggestions: None,
            own_cut: false,
            _subscriptions: Vec::new(),
        }
    }

    /// Shows the style in use of `target` as it is stored now. Another
    /// target starts closed and with nothing said; the same one keeps a
    /// choice not saved yet.
    pub fn show(
        &mut self,
        target: Option<StyleTarget>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let same = self.target == target;
        let kept = (same && self.draft != self.saved).then_some(self.draft);
        if !same {
            self.notice = None;
            self.open = false;
        }
        self.target = target;
        self.read(cx);
        if let Some(kept) = kept
            && self.offers(kept.pick)
        {
            self.draft = kept;
        }
        self.fill_select(window, cx);
        self.measure_look_change(cx);
        self.read_suggestions(cx);
        cx.notify();
    }

    /// What *Change* does.
    fn change(&mut self, cx: &mut Context<Self>) {
        self.open = true;
        self.notice = None;
        cx.notify();
    }

    #[cfg(test)]
    pub fn open_for_tests(&mut self, cx: &mut Context<Self>) {
        self.change(cx);
        assert!(self.in_effect().is_some(), "no style to show");
    }

    /// Whether a choice was made and not saved.
    pub fn dirty(&self) -> bool {
        self.draft != self.saved
    }

    /// Where the choice not saved is made.
    pub fn to_save(&self, cx: &App) -> Option<kit::LeadTo> {
        let select = self.select.as_ref()?;
        Some(kit::LeadTo::field(select, cx))
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        self.unavailable = None;
        self.styles.clear();
        self.followers.clear();
        self.channel_default = None;
        self.has_channel = false;
        self.version = false;
        let mut saved = Choice {
            pick: Pick::Nothing,
            switches: StyleSwitches::none(),
        };
        match self.target {
            Some(StyleTarget::Channel(channel)) => match bardo.default_style(channel) {
                Ok(view) => {
                    if let Some(default) = view.default {
                        saved = Choice {
                            pick: Pick::Style(default.style),
                            switches: default.switches,
                        };
                    }
                    self.styles = view.styles;
                    self.followers = view.followers;
                }
                Err(error) => self.unavailable = Some(error.message()),
            },
            Some(StyleTarget::Video(video)) => match bardo.style_for_video(video) {
                Ok(view) => {
                    saved = match view.choice {
                        VideoStyle::FollowChannel => Choice {
                            pick: Pick::Follow,
                            switches: StyleSwitches::none(),
                        },
                        VideoStyle::Own(own) => Choice {
                            pick: Pick::Style(own.style),
                            switches: own.switches,
                        },
                        VideoStyle::NoStyle => saved,
                    };
                    self.channel_default = view.channel_default;
                    self.has_channel = view.has_channel;
                    self.version = view.version;
                    self.styles = view.styles;
                }
                Err(error) => self.unavailable = Some(error.message()),
            },
            None => {}
        }
        self.saved = saved;
        self.draft = saved;
    }

    /// Whether the picker has a line for `pick`.
    fn offers(&self, pick: Pick) -> bool {
        match pick {
            Pick::Follow => self.has_channel,
            Pick::Nothing => true,
            Pick::Style(id) => self.style(id).is_some(),
        }
    }

    fn style(&self, id: LearnedStyleId) -> Option<&LearnedStyle> {
        self.styles.iter().find(|style| style.id == id)
    }

    fn is_channel(&self) -> bool {
        matches!(self.target, Some(StyleTarget::Channel(_)))
    }

    /// The picker's lines: following the channel (a video that has one),
    /// no style, then the styles on offer.
    fn choices(&self, bardo: &Bardo) -> Vec<PickChoice> {
        let mut choices = Vec::new();
        if self.has_channel {
            let followed = self
                .channel_default
                .and_then(|default| self.style(default.style));
            let title = match followed {
                Some(style) => bardo
                    .text_with(Text::StyleUseFollowNamed, &[("style", style.name())])
                    .into(),
                None => tr(bardo, Text::StyleUseFollowNone),
            };
            choices.push(PickChoice {
                value: Pick::Follow,
                title,
            });
        }
        choices.push(PickChoice {
            value: Pick::Nothing,
            title: tr(
                bardo,
                if self.is_channel() {
                    Text::StyleUseChannelNone
                } else {
                    Text::StyleUseNone
                },
            ),
        });
        choices.extend(self.styles.iter().map(|style| {
            let owner = tr(
                bardo,
                if style.is_global() {
                    Text::WorldOwnerGlobal
                } else {
                    Text::WorldOwnerProject
                },
            );
            PickChoice {
                value: Pick::Style(style.id),
                title: format!("{} · {owner}", style.name()).into(),
            }
        }));
        choices
    }

    fn fill_select(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choices = self.choices(self.bardo.read(cx));
        let selected = choices
            .iter()
            .position(|choice| choice.value == self.draft.pick)
            .map(IndexPath::new);
        let items = SearchableVec::new(choices);
        match &self.select {
            Some(select) => select.update(cx, |select, cx| {
                select.set_items(items, window, cx);
                select.set_selected_index(selected, window, cx);
            }),
            None => {
                let select =
                    cx.new(|cx| SelectState::new(items, selected, window, cx).searchable(true));
                self._subscriptions = vec![cx.subscribe(
                    &select,
                    |this, _, event: &SelectEvent<SearchableVec<PickChoice>>, cx| {
                        let SelectEvent::Confirm(Some(pick)) = event else {
                            return;
                        };
                        this.pick(*pick, cx);
                    },
                )];
                self.select = Some(select);
            }
        }
    }

    /// Picks a line. A style starts with every section that has text on.
    fn pick(&mut self, pick: Pick, cx: &mut Context<Self>) {
        if self.draft.pick == pick {
            return;
        }
        let switches = match pick {
            Pick::Style(id) if Pick::Style(id) == self.saved.pick => self.saved.switches,
            Pick::Style(id) => self
                .style(id)
                .map(|style| StyleSwitches::every_section_of(&style.text))
                .unwrap_or_default(),
            Pick::Follow | Pick::Nothing => StyleSwitches::none(),
        };
        self.draft = Choice { pick, switches };
        self.notice = None;
        self.measure_look_change(cx);
        self.read_suggestions(cx);
        cx.notify();
    }

    /// Reads what *Apply* would do with the style in effect, and whether
    /// the video holds cut settings of its own.
    pub fn read_suggestions(&mut self, cx: &mut Context<Self>) {
        let style = self.in_effect().map(|used| used.style);
        let bardo = self.bardo.read(cx);
        self.own_cut = match self.target {
            Some(StyleTarget::Video(video)) => {
                bardo.own_cut(video).is_ok_and(|own| !own.is_empty())
            }
            _ => false,
        };
        self.suggestions = match (self.target, style) {
            (Some(StyleTarget::Channel(channel)), Some(style)) => {
                bardo.channel_suggestions(channel, style).ok()
            }
            (Some(StyleTarget::Video(video)), Some(style)) => {
                bardo.video_suggestions(video, style).ok()
            }
            _ => None,
        };
    }

    /// Writes the suggestions of the style in effect to the channel or
    /// the video.
    fn apply(&mut self, cx: &mut Context<Self>) {
        if self.dirty() {
            return;
        }
        let (Some(target), Some(style)) = (self.target, self.in_effect().map(|used| used.style))
        else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let result = match target {
            StyleTarget::Channel(channel) => bardo
                .apply_suggestions_to_channel(channel, style)
                .map(|_| ()),
            StyleTarget::Video(video) => bardo.apply_suggestions_to_video(video, style).map(|_| ()),
        };
        self.notice = Some(match &result {
            Ok(()) => Notice::Applied,
            Err(error) => Notice::Error(error.message()),
        });
        self.read_suggestions(cx);
        if result.is_ok() {
            match target {
                StyleTarget::Channel(_) => cx.emit(SuggestionsApplied),
                StyleTarget::Video(_) => cx.emit(StyleUseChanged),
            }
        }
        cx.notify();
    }

    /// The video follows its channel's captions, transition and motion
    /// again.
    fn clear_own_cut(&mut self, cx: &mut Context<Self>) {
        let Some(StyleTarget::Video(video)) = self.target else {
            return;
        };
        let result = self.bardo.read(cx).clear_own_cut(video);
        self.notice = Some(match &result {
            Ok(()) => Notice::Cleared,
            Err(error) => Notice::Error(error.message()),
        });
        self.read_suggestions(cx);
        if result.is_ok() {
            cx.emit(StyleUseChanged);
        }
        cx.notify();
    }

    /// The learned style whose look `choice` draws the target in: its
    /// style in use with Visual on and a render line.
    fn learned_look_of(&self, choice: Choice) -> Option<(LearnedStyleId, String)> {
        let used = match choice.pick {
            Pick::Follow => self.channel_default?,
            Pick::Nothing => return None,
            Pick::Style(style) => StyleInUse {
                style,
                switches: choice.switches,
            },
        };
        let style = self.style(used.style)?;
        used.look(&style.text)
            .map(|look| (style.id, look.line().to_owned()))
    }

    /// Reads what is drawn in the learned look the draft leaves, or else
    /// the one it takes, when it changes the look; `None` when it does
    /// not. The images in the look it leaves are the ones that become
    /// another look.
    fn measure_look_change(&mut self, cx: &mut Context<Self>) {
        let saved = self.learned_look_of(self.saved);
        let draft = self.learned_look_of(self.draft);
        self.look_change =
            if saved.as_ref().map(|(_, line)| line) == draft.as_ref().map(|(_, line)| line) {
                None
            } else {
                saved.or(draft).and_then(|(style, _)| {
                    let used = self.bardo.read(cx).learned_look_use(style).ok()?;
                    Some((style, used))
                })
            };
    }

    /// The style and switches the draft makes the target with.
    fn in_effect(&self) -> Option<StyleInUse> {
        match self.draft.pick {
            Pick::Follow => self.channel_default,
            Pick::Nothing => None,
            Pick::Style(style) => Some(StyleInUse {
                style,
                switches: self.draft.switches,
            }),
        }
    }

    /// Touches a switch. On a video that follows its channel the choice
    /// becomes its own, starting from the channel's.
    fn switch(
        &mut self,
        section: StyleSection,
        on: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(used) = self.in_effect() else {
            return;
        };
        let was_following = self.draft.pick == Pick::Follow;
        self.draft = Choice {
            pick: Pick::Style(used.style),
            switches: used.switches.with(section, on),
        };
        self.notice = was_following.then_some(Notice::NowOwn);
        if was_following {
            self.fill_select(window, cx);
        }
        self.measure_look_change(cx);
        self.read_suggestions(cx);
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.target else {
            return;
        };
        let used = |style, switches| StyleInUse { style, switches };
        let draft = self.draft;
        let result = match target {
            StyleTarget::Channel(channel) => {
                let default = match draft.pick {
                    Pick::Style(style) => Some(used(style, draft.switches)),
                    Pick::Follow | Pick::Nothing => None,
                };
                self.bardo
                    .read(cx)
                    .set_default_style(channel, default)
                    .map(|_| ())
            }
            StyleTarget::Video(video) => {
                let choice = match draft.pick {
                    Pick::Follow => VideoStyle::FollowChannel,
                    Pick::Nothing => VideoStyle::NoStyle,
                    Pick::Style(style) => VideoStyle::Own(used(style, draft.switches)),
                };
                self.bardo
                    .read(cx)
                    .set_style_for_video(video, choice)
                    .map(|_| ())
            }
        };
        match result {
            Ok(()) => {
                self.read(cx);
                self.fill_select(window, cx);
                self.look_change = None;
                self.read_suggestions(cx);
                self.notice = Some(Notice::Saved);
                cx.emit(StyleUseChanged);
            }
            Err(error) => {
                // What is on offer may have changed (a style deleted
                // meanwhile): read it again, keeping the choice if it
                // still can be made.
                self.read(cx);
                if self.offers(draft.pick) {
                    self.draft = draft;
                }
                self.fill_select(window, cx);
                self.read_suggestions(cx);
                self.notice = Some(Notice::Error(error.message()));
            }
        }
        cx.notify();
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.draft = self.saved;
        self.notice = None;
        self.look_change = None;
        self.open = false;
        self.fill_select(window, cx);
        self.read_suggestions(cx);
        cx.notify();
    }

    /// One line that says what is in use: the style and its sections.
    fn summary(&self, bardo: &Bardo) -> SharedString {
        let Some(used) = self.in_effect() else {
            return match (self.draft.pick, self.is_channel()) {
                (Pick::Follow, _) => tr(bardo, Text::StyleUseFollowNone),
                (_, true) => tr(bardo, Text::StyleUseChannelNone),
                (_, false) => tr(bardo, Text::StyleUseNone),
            };
        };
        let Some(style) = self.style(used.style) else {
            return tr(bardo, Text::StyleUseNone);
        };
        let name = match self.draft.pick {
            Pick::Follow => {
                bardo.text_with(Text::StyleUseSummaryFollow, &[("style", style.name())])
            }
            _ => style.name().to_owned(),
        };
        let acting: Vec<String> = StyleSwitches::SWITCHABLE
            .into_iter()
            .filter(|section| used.acts(&style.text, *section))
            .map(|section| bardo.text(Text::StyleSectionName(section)).to_string())
            .collect();
        if acting.is_empty() {
            bardo
                .text_with(Text::StyleUseSummaryNoSections, &[("style", &name)])
                .into()
        } else {
            bardo
                .text_with(
                    Text::StyleUseSummarySections,
                    &[("style", &name), ("sections", &acting.join(", "))],
                )
                .into()
        }
    }

    /// One section: its switch, where its text goes, and the text.
    fn render_section(
        &self,
        ix: usize,
        section: StyleSection,
        used: StyleInUse,
        style: &LearnedStyle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let muted = cx.theme().muted_foreground;
        let words = style.text.section(section);
        // Visual draws with the render line; its text is the framing
        // notes, which may be empty (#387).
        let visual = section == StyleSection::Visual;
        let empty = !can_act(&style.text, section);
        let on = !empty && used.switches.is_on(section);
        let state = if empty {
            None
        } else if on {
            Some(kit::chip(
                Tone::Success,
                tr(bardo, Text::StyleUseSectionOn),
                cx,
            ))
        } else {
            Some(kit::chip(
                Tone::Neutral,
                tr(bardo, Text::StyleUseSectionOff),
                cx,
            ))
        };
        let below = if empty {
            div()
                .text_caption()
                .text_color(muted)
                .child(tr(
                    bardo,
                    if visual {
                        Text::StyleUseVisualNoLine
                    } else {
                        Text::StyleUseSectionEmpty
                    },
                ))
                .into_any_element()
        } else if visual {
            let label = |text: Text| div().text_caption().font_semibold().child(tr(bardo, text));
            v_flex()
                .w_full()
                .gap_1()
                .child(
                    div()
                        .text_caption()
                        .text_color(muted)
                        .child(tr(bardo, Text::StyleUseSectionWhere(section))),
                )
                .child(label(Text::LearnedStyleRenderLine))
                .child(
                    kit::gauged(kit::well(cx).w_full().text_caption())
                        .child(SharedString::from(style.text.render_line().to_owned())),
                )
                .when(!words.is_empty(), |column| {
                    column.child(label(Text::StyleUseFramingNotes)).child(
                        kit::gauged(kit::well(cx).w_full().text_caption())
                            .child(SharedString::from(words.to_owned())),
                    )
                })
                .into_any_element()
        } else {
            v_flex()
                .w_full()
                .gap_1()
                .child(
                    div()
                        .text_caption()
                        .text_color(muted)
                        .child(tr(bardo, Text::StyleUseSectionWhere(section))),
                )
                .child(
                    kit::gauged(kit::well(cx).w_full().text_caption())
                        .child(SharedString::from(words.to_owned())),
                )
                .into_any_element()
        };
        v_flex()
            .w_full()
            .gap_1()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        kit::checkbox(
                            ("style-use-section", ix),
                            tr(bardo, Text::StyleSectionName(section)),
                            on,
                        )
                        .disabled(empty)
                        .on_click(cx.listener(
                            move |this, checked: &bool, window, cx| {
                                this.switch(section, *checked, window, cx)
                            },
                        )),
                    )
                    .children(state)
                    .when(visual, |row| {
                        row.child(guide::info(
                            bardo,
                            "style-use-visual-info",
                            tr(bardo, Text::StyleUseSectionWhere(section)),
                            guide::refs::STYLES_LEARNED_LOOK,
                        ))
                    }),
            )
            .child(below)
            .into_any_element()
    }

    /// The sections of the style in effect; nothing without one.
    fn render_sections(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let used = self.in_effect()?;
        let style = self.style(used.style)?.clone();
        let rows: Vec<AnyElement> = StyleSwitches::SWITCHABLE
            .into_iter()
            .enumerate()
            .map(|(ix, section)| self.render_section(ix, section, used, &style, cx))
            .collect();
        let bardo = self.bardo.read(cx);
        let muted = cx.theme().muted_foreground;
        let small = |text: Text| {
            div()
                .text_caption()
                .text_color(muted)
                .child(tr(bardo, text))
        };
        Some(
            v_flex()
                .w_full()
                .gap_3()
                .child(
                    v_flex()
                        .w_full()
                        .gap_1()
                        .child(
                            div()
                                .text_body()
                                .font_semibold()
                                .child(tr(bardo, Text::StyleUseSectionsTitle)),
                        )
                        .when(self.draft.pick == Pick::Follow, |heading| {
                            heading.child(small(Text::StyleUseSectionsFollowHint))
                        }),
                )
                .children(rows)
                .when(self.version, |sections| {
                    sections.child(small(Text::StyleUseVersionHint))
                })
                .children(self.look_change.map(|(style, used)| {
                    let name = self
                        .style(style)
                        .map(|style| style.text.name().to_owned())
                        .unwrap_or_default();
                    kit::notice(
                        Tone::Warning,
                        SharedString::from(bardo.text_with(
                            Text::StyleUseVisualSwitch,
                            &[
                                ("style", &name),
                                ("videos", &used.videos.to_string()),
                                ("pictures", &used.pictures.to_string()),
                            ],
                        )),
                        cx,
                    )
                    .text_caption()
                }))
                .into_any_element(),
        )
    }

    /// The videos in progress a change of the channel's default reaches,
    /// listed while a change waits to be saved.
    fn render_followers(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.is_channel() || !self.dirty() {
            return None;
        }
        let bardo = self.bardo.read(cx);
        if self.followers.is_empty() {
            return Some(
                kit::notice(Tone::Neutral, tr(bardo, Text::StyleUseFollowersNone), cx)
                    .text_caption()
                    .into_any_element(),
            );
        }
        let count = self.followers.len().to_string();
        let more = self.followers.len().saturating_sub(FOLLOWERS_NAMED);
        Some(
            v_flex()
                .w_full()
                .gap_1()
                .child(
                    kit::notice(
                        Tone::Warning,
                        SharedString::from(
                            bardo.text_with(Text::StyleUseFollowers, &[("n", &count)]),
                        ),
                        cx,
                    )
                    .text_caption(),
                )
                .child(
                    kit::well(cx).w_full().text_caption().child(
                        v_flex()
                            .w_full()
                            .gap(kit::scaled(2.))
                            .children(
                                self.followers
                                    .iter()
                                    .take(FOLLOWERS_NAMED)
                                    .map(|title| div().child(SharedString::from(title.clone()))),
                            )
                            .when(more > 0, |list| {
                                list.child(div().text_color(cx.theme().muted_foreground).child(
                                    SharedString::from(bardo.text_with(
                                        Text::StyleUseFollowersMore,
                                        &[("n", &more.to_string())],
                                    )),
                                ))
                            }),
                    ),
                )
                .into_any_element(),
        )
    }

    fn render_notice(&self, cx: &App) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let (tone, text) = match self.notice? {
            Notice::Saved if self.is_channel() => (Tone::Success, Text::StyleUseSavedChannel),
            Notice::Saved => (Tone::Success, Text::StyleUseSaved),
            Notice::NowOwn => (Tone::Neutral, Text::StyleUseNowOwn),
            Notice::Applied if self.is_channel() => (Tone::Success, Text::StyleAppliedChannel),
            Notice::Applied => (Tone::Success, Text::StyleAppliedVideo),
            Notice::Cleared if self.has_channel => (Tone::Success, Text::StyleApplyCleared),
            Notice::Cleared => (Tone::Success, Text::StyleApplyClearedLoose),
            Notice::Error(text) => (Tone::Danger, text),
        };
        Some(
            kit::said(tone, text, bardo, cx)
                .text_caption()
                .into_any_element(),
        )
    }

    /// The picker, the sections and Save.
    fn render_choice(&self, cx: &mut Context<Self>) -> AnyElement {
        let sections = self.render_sections(cx);
        let suggestions = self.render_suggestions(cx);
        let own_cut = self.render_own_cut(cx);
        let followers = self.render_followers(cx);
        let notice = self.render_notice(cx);
        let bardo = self.bardo.read(cx);
        let muted = cx.theme().muted_foreground;
        let none_yet = self.styles.is_empty().then(|| {
            let text = if self.is_channel() || self.has_channel {
                Text::StyleUseNoStyles
            } else {
                Text::StyleUseNoStylesLoose
            };
            div()
                .text_caption()
                .text_color(muted)
                .child(tr(bardo, text))
        });
        let dirty = self.dirty();
        let picker = self.select.as_ref().map(|select| {
            let select = kit::select(select).search_placeholder(tr(bardo, Text::StyleUsePick));
            kit::with_label(tr(bardo, Text::StyleUseLabel), select)
        });
        let closes = !self.is_channel();
        v_flex()
            .w_full()
            .gap_3()
            .child(
                v_flex()
                    .w_full()
                    .gap_1()
                    .child(
                        div()
                            .text_caption()
                            .text_color(muted)
                            .child(tr(bardo, Text::StyleUseLabel)),
                    )
                    .children(picker)
                    .children(none_yet),
            )
            .children(sections)
            .children(suggestions)
            .children(own_cut)
            .children(followers)
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .flex_wrap()
                    .child(
                        kit::button(
                            "style-use-save",
                            tr(bardo, Text::StyleUseSave),
                            kit::lead_if(dirty, kit::Lead::Decision),
                        )
                        .disabled(!dirty)
                        .on_click(
                            cx.listener(|this, _: &ClickEvent, window, cx| this.save(window, cx)),
                        ),
                    )
                    .when(closes, |row| {
                        row.child(
                            kit::button(
                                "style-use-close",
                                tr(bardo, Text::StyleUseClose),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| this.cancel(window, cx),
                            )),
                        )
                    })
                    .when(dirty && notice.is_none(), |row| {
                        row.child(
                            div()
                                .text_caption()
                                .text_color(muted)
                                .child(tr(bardo, Text::StyleUseUnsaved)),
                        )
                    })
                    .children(notice),
            )
            .into_any_element()
    }

    /// The suggested settings of the style in effect, each now and as
    /// suggested with the line of the analyses it comes from, and *Apply*
    /// (#390). Nothing without a style, or when it suggests nothing.
    fn render_suggestions(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let suggestions = self.suggestions.as_ref()?;
        let bardo = self.bardo.read(cx);
        let muted = cx.theme().muted_foreground;
        let small = |text: Text| {
            div()
                .text_caption()
                .text_color(muted)
                .child(tr(bardo, text))
        };
        let heading = h_flex()
            .gap_1()
            .items_center()
            .child(
                div()
                    .text_body()
                    .font_semibold()
                    .child(tr(bardo, Text::StyleSuggestedTitle)),
            )
            .child(guide::info(
                bardo,
                "style-use-suggested-info",
                tr(bardo, Text::StyleSuggestedHint),
                guide::refs::STYLES_APPLY,
            ));
        if suggestions.rows.is_empty() {
            return Some(
                v_flex()
                    .w_full()
                    .gap_1()
                    .child(heading)
                    .child(small(Text::StyleApplyNone))
                    .into_any_element(),
            );
        }
        let rows = suggestions.rows.iter().map(|row| {
            let now = row.now.label(bardo);
            let value = if row.changes {
                bardo.text_with(
                    Text::StyleApplyChange,
                    &[("now", &now), ("suggested", &row.suggested.label(bardo))],
                )
            } else {
                bardo.text_with(Text::StyleApplySame, &[("now", &now)])
            };
            // A colour stands between its swatches: the one held now
            // before the words, the suggested one after them.
            let value = h_flex()
                .max_w_full()
                .min_w_0()
                .gap_2()
                .items_center()
                .when(!row.changes, |value| value.text_color(muted))
                .children(value_swatch(row.now, cx))
                .child(div().min_w_0().child(SharedString::from(value)))
                .children(
                    row.changes
                        .then(|| value_swatch(row.suggested, cx))
                        .flatten(),
                );
            v_flex()
                .w_full()
                .gap(kit::scaled(2.))
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .text_body()
                        .child(
                            div()
                                .min_w_0()
                                .text_color(muted)
                                .child(tr(bardo, setting_label(row.setting))),
                        )
                        .child(value),
                )
                .children(row.reason.as_ref().map(|reason| {
                    div()
                        .text_caption()
                        .italic()
                        .text_color(muted)
                        .child(SharedString::from(reason.clone()))
                }))
        });
        // Apply acts with the style as saved: a pick not saved yet waits.
        let unsaved = self.dirty();
        let changes = suggestions.changes_anything();
        let (label, hint) = if self.is_channel() {
            (Text::StyleApplyChannel, Text::StyleApplyChannelHint)
        } else {
            (Text::StyleApplyVideo, Text::StyleApplyVideoHint)
        };
        Some(
            kit::well(cx)
                .w_full()
                .child(
                    v_flex()
                        .w_full()
                        .gap_2()
                        .child(heading)
                        .children(rows)
                        .child(small(hint))
                        .child(small(Text::StyleApplyNarration))
                        .children((suggestions.composes_again > 0).then(|| {
                            let line = crate::graphics::counted(
                                bardo,
                                suggestions.composes_again,
                                Text::GraphicsApplyRecomposesOne,
                                Text::GraphicsApplyRecomposesMany,
                            );
                            kit::notice(Tone::Info, line, cx).text_caption()
                        }))
                        .when(suggestions.reads_poorly, |block| {
                            block.child(
                                kit::notice(
                                    Tone::Warning,
                                    tr(bardo, Text::GraphicsApplyReadsPoorly),
                                    cx,
                                )
                                .text_caption(),
                            )
                        })
                        .when(suggestions.cut_built, |block| {
                            block.child(
                                kit::notice(Tone::Warning, tr(bardo, Text::StyleApplyCutBuilt), cx)
                                    .text_caption(),
                            )
                        })
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .flex_wrap()
                                .child(
                                    kit::button(
                                        "style-apply",
                                        tr(bardo, label),
                                        kit::Rank::Secondary,
                                    )
                                    .disabled(!changes || unsaved)
                                    .on_click(
                                        cx.listener(|this, _: &ClickEvent, _, cx| this.apply(cx)),
                                    ),
                                )
                                .when(unsaved, |row| row.child(small(Text::StyleApplySaveFirst)))
                                .when(!changes && !unsaved, |row| {
                                    row.child(small(Text::StyleApplyNothing))
                                }),
                        ),
                )
                .into_any_element(),
        )
    }

    /// A video's own captions, transition and motion, with the way back
    /// to its channel's (#390).
    fn render_own_cut(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.is_channel() || !self.own_cut {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let back = if self.has_channel {
            Text::StyleApplyClear
        } else {
            Text::StyleApplyClearLoose
        };
        Some(
            h_flex()
                .gap_2()
                .items_center()
                .flex_wrap()
                .child(
                    div()
                        .text_caption()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr(bardo, Text::StyleApplyOwnCut)),
                )
                .child(
                    kit::button("style-own-cut-clear", tr(bardo, back), kit::Rank::Quiet).on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.clear_own_cut(cx)),
                    ),
                )
                .into_any_element(),
        )
    }

    /// The title with its ⓘ.
    fn render_title(&self, cx: &App) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let (title, hint, id, at): (Text, Text, &'static str, GuideRef) = if self.is_channel() {
            (
                Text::StyleUseChannelTitle,
                Text::StyleUseChannelHint,
                "style-use-channel-info",
                guide::refs::CHANNELS_DEFAULT_STYLE,
            )
        } else {
            (
                Text::StyleUseVideoTitle,
                Text::StyleUseVideoHint,
                "style-use-video-info",
                guide::refs::PROJECTS_LEARNED_STYLE,
            )
        };
        let heading = if self.is_channel() {
            div()
                .text_body()
                .font_semibold()
                .child(tr(bardo, title))
                .into_any_element()
        } else {
            div()
                .text_caption()
                .font_semibold()
                .text_color(cx.theme().muted_foreground)
                .child(tr(bardo, title).to_uppercase())
                .into_any_element()
        };
        h_flex()
            .gap_1()
            .items_center()
            .child(heading)
            .child(guide::info(bardo, id, tr(bardo, hint), at))
            .into_any_element()
    }
}

impl Render for StyleUsePanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.target.is_none() {
            return div().into_any_element();
        }
        let title = self.render_title(cx);
        if let Some(why) = self.unavailable {
            let bardo = self.bardo.read(cx);
            return v_flex()
                .w_full()
                .gap_2()
                .child(title)
                .child(kit::note_said(why, bardo, cx))
                .into_any_element();
        }
        // A channel's card shows the choice at once; a video's settings
        // show one line until Change.
        let body = if self.is_channel() || self.open {
            self.render_choice(cx)
        } else {
            let notice = self.render_notice(cx);
            let bardo = self.bardo.read(cx);
            v_flex()
                .w_full()
                .gap_1()
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .flex_wrap()
                        .child(div().text_body().min_w_0().child(self.summary(bardo)))
                        .child(
                            kit::button(
                                "style-use-change",
                                tr(bardo, Text::StyleUseChange),
                                kit::Rank::Secondary,
                            )
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change(cx))),
                        ),
                )
                .children(notice)
                .into_any_element()
        };
        v_flex()
            .w_full()
            .gap_2()
            .child(title)
            .child(body)
            .into_any_element()
    }
}
