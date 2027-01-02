//! Lining a source's file up with the video at its link (#716): the source
//! had highlights before it had a file, and they are timed on the link. One
//! of them plays in the file chosen, and the user says where in it that
//! moment starts. What moves and what is left out lives in `bardo_app`.

use std::time::Duration;

use bardo_app::bardo_domain::{HighlightId, SourceFile};
use bardo_app::{Bardo, SourceMatch, SourceVideoError, Text};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, IconName, StyledExt as _};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Entity, ImageSource, ObjectFit, SharedString,
    Subscription, Window, div, img,
};

use super::transcript::{Player, SourceTab, is_narrow};
use super::{HighlightsScreen, Notice};
use crate::guide;
use crate::icons::Lucide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::miniatures::MiniatureLoader;
use crate::parts::{FormField, Inspector};
use crate::shell::tr;

/// The moment's picture: how high, and the most it is wide.
const PICTURE: (f32, f32) = (200., 356.);
/// The most of the window's height it takes, so that the buttons under it
/// stay in sight in a small one.
const PICTURE_SHARE: f32 = 0.3;
/// How wide the field of a time is.
const TIME_WIDTH: f32 = 120.;
/// What each button moves the moment by, in milliseconds.
const MOVES: [(i64, Lucide, Text); 4] = [
    (-5_000, Lucide::ChevronsLeft, Text::HighlightFiveEarlier),
    (-500, Lucide::ChevronLeft, Text::HighlightHalfEarlier),
    (500, Lucide::ChevronRight, Text::HighlightHalfLater),
    (5_000, Lucide::ChevronsRight, Text::HighlightFiveLater),
];

/// The file being held against the link.
struct Held {
    found: SourceMatch,
    /// The highlight whose video asked for the file: it opens afterwards.
    by: Option<HighlightId>,
    player: Option<Player>,
    starts: Entity<InputState>,
    /// What is wrong with the time typed.
    wrong: Option<Text>,
    _typed: Subscription,
}

#[derive(Default)]
pub(super) struct Matching {
    held: Option<Held>,
    /// The highlight whose video asked for the file being chosen.
    asked_by: Option<HighlightId>,
    pictures: MiniatureLoader,
}

impl Matching {
    /// The file being chosen is for the source, not for one highlight.
    pub(super) fn forget_asker(&mut self) {
        self.asked_by = None;
    }
}

/// A time as the field takes it, to the tenth where it is not whole.
fn typed_time(bardo: &Bardo, at: Duration) -> String {
    let tenths = at.as_millis() / 100;
    let whole = bardo.clock((tenths / 10) as u64);
    match tenths % 10 {
        0 => whole,
        tenth => bardo.localized_decimal(&format!("{whole}.{tenth}")),
    }
}

impl HighlightsScreen {
    /// Whether the open source has only its link so far.
    pub(super) fn awaits_file(&self) -> bool {
        self.rows
            .iter()
            .any(|row| Some(row.id) == self.form.id() && row.awaits_file)
    }

    /// Asks for the file of a source that has only its link, for the video
    /// of the highlight `by` or for all of them.
    pub(super) fn ask_for_file(
        &mut self,
        by: Option<HighlightId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.keep_words(cx);
        self.pick_tab(SourceTab::Details, window, cx);
        self.choose(window, cx);
        self.matching.asked_by = by;
    }

    /// The way to give the file, where something needs it.
    pub(super) fn needs_file(
        &self,
        id: &'static str,
        why: Text,
        by: Option<HighlightId>,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let bardo = self.bardo.read(cx);
        v_flex()
            .gap_2()
            .child(kit::note_said(why, bardo, cx))
            .child(h_flex().child(
                kit::button(id, tr(bardo, Text::SourceChoose), kit::Rank::Secondary).on_click(
                    cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.ask_for_file(by, window, cx)
                    }),
                ),
            ))
    }

    /// Holds `file` against the open source's link. Returns whether there
    /// is a moment to go by; with none there is nothing to line up.
    pub(super) fn hold_file(
        &mut self,
        file: &SourceFile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<bool, SourceVideoError> {
        let Some(id) = self.form.id() else {
            return Ok(false);
        };
        self.drop_held(window, cx);
        let by = self.matching.asked_by.take();
        let Some(found) = (self.bardo.read(cx)).match_source_file(id, file.clone(), by)? else {
            return Ok(false);
        };
        let text = typed_time(self.bardo.read(cx), found.in_file());
        let starts = cx.new(|cx| InputState::new(window, cx).default_value(text));
        let typed = cx.subscribe_in(&starts, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                this.take_time(window, cx);
            }
        });
        self.matching.held = Some(Held {
            found,
            by,
            player: None,
            starts,
            wrong: None,
            _typed: typed,
        });
        self.form_scroll.set_offset(Default::default());
        self.show_moment(cx);
        Ok(true)
    }

    /// Puts the file held away: nothing was saved of it.
    pub(super) fn drop_held(&mut self, window: &mut Window, cx: &mut App) {
        if let Some(held) = self.matching.held.take()
            && let Some(player) = held.player
        {
            player.free(window, cx);
        }
    }

    pub(super) fn stop_held(&mut self) {
        if let Some(player) = self.matching.held.as_mut().and_then(|h| h.player.as_mut()) {
            player.player.stop();
        }
    }

    pub(super) fn plays_held(&self) -> bool {
        (self.matching.held.as_ref())
            .and_then(|held| held.player.as_ref())
            .is_some_and(|player| player.player.is_playing())
    }

    /// The picture where the moment starts, or the moment again while it
    /// plays.
    fn show_moment(&mut self, cx: &mut Context<Self>) {
        let Some(held) = self.matching.held.as_mut() else {
            return;
        };
        let at = held.found.in_file();
        if let Some(player) = held.player.as_mut() {
            if player.player.is_playing() {
                player.player.play_from(at);
            } else {
                // Its last picture is of another place.
                held.player = None;
            }
        }
        let picture = held.found.file().path.clone().map(|path| (path, at));
        let bardo = self.bardo.clone();
        self.matching.pictures.want_frames(
            picture.into_iter().collect::<Vec<_>>(),
            &bardo,
            |this: &mut Self| &mut this.matching.pictures,
            cx,
        );
        cx.notify();
    }

    fn toggle_held(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let playing = self.plays_held();
        // What was typed counts, though its field was not left.
        if !playing && !self.take_time(window, cx) {
            return;
        }
        let Some(held) = self.matching.held.as_mut() else {
            return;
        };
        if held.player.is_none() {
            match self.bardo.read(cx).match_player(&held.found) {
                Ok(player) => held.player = Some(Player::new(player)),
                Err(error) => {
                    self.notice = Some(Notice::Problem(error.message()));
                    cx.notify();
                    return;
                }
            }
        }
        if let Some(player) = held.player.as_mut() {
            if playing {
                player.player.stop();
            } else {
                // Always from the start: that is what is being checked.
                player.player.play_from(held.found.in_file());
            }
        }
        cx.notify();
    }

    fn move_held(&mut self, by: i64, window: &mut Window, cx: &mut Context<Self>) {
        // What was typed counts, though its field was not left.
        self.take_time(window, cx);
        if let Some(held) = self.matching.held.as_mut() {
            held.found.move_by(by);
        }
        self.say_time(window, cx);
        self.show_moment(cx);
    }

    /// Takes the time as it stands in its field. Returns whether it is one.
    fn take_time(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(held) = self.matching.held.as_mut() else {
            return false;
        };
        let typed = held.starts.read(cx).value();
        // The field shows tenths: one left as it is changes nothing.
        if typed.trim() == typed_time(self.bardo.read(cx), held.found.in_file()) {
            held.wrong = None;
            return true;
        }
        held.wrong = held.found.starts_at(&typed).err();
        let taken = held.wrong.is_none();
        if taken {
            self.say_time(window, cx);
            self.show_moment(cx);
        }
        cx.notify();
        taken
    }

    fn say_time(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(held) = self.matching.held.as_mut() else {
            return;
        };
        held.wrong = None;
        let text = typed_time(self.bardo.read(cx), held.found.in_file());
        held.starts
            .update(cx, |input, cx| input.set_value(text, window, cx));
    }

    /// The file is the source's, with its highlights where they are in it.
    fn take_held(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.take_time(window, cx) {
            return;
        }
        let Some((found, by)) =
            (self.matching.held.as_ref()).map(|held| (held.found.clone(), held.by))
        else {
            return;
        };
        let taken = self
            .bardo
            .update(cx, |bardo, _| bardo.take_matched_file(&found));
        match taken {
            Ok(_) => {
                self.drop_held(window, cx);
                self.file_given(found.file().clone(), Text::SourceMatched, window, cx);
                // Back to what the file was asked for.
                if by.is_some() {
                    self.pick_tab(SourceTab::Highlights, window, cx);
                    self.open_highlight(by, window, cx);
                    self.reveal_opened();
                }
            }
            Err(error) => self.notice = Some(Notice::Problem(error.message())),
        }
        cx.notify();
    }

    /// Whether a file is being lined up, which takes the form's place.
    pub(super) fn lines_up(&self) -> bool {
        self.matching.held.is_some()
    }

    /// The question in place of the source's form, while a file is held.
    pub(super) fn match_inspector(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Inspector> {
        let held = self.matching.held.as_mut()?;
        if let Some(player) = held.player.as_mut()
            && player.player.needs_ticks()
        {
            player.advance(window, cx);
            let end = held.found.plays().map(|stretch| stretch.end);
            if end.is_some_and(|end| player.player.position() >= end) {
                player.player.stop();
            }
            window.request_animation_frame();
        }
        let held = self.matching.held.as_ref()?;
        let found = &held.found;
        let bardo = self.bardo.read(cx);
        let playing = self.plays_held();
        let plays = found.plays().is_some();

        let facts = &found.file().facts;
        let room = crate::appearance::measure(window.viewport_size().height);
        let height = PICTURE.0.min(room * PICTURE_SHARE);
        let shape = facts.width.max(1) as f32 / facts.height.max(1) as f32;
        let width = (height * shape).min(PICTURE.1);
        let picture = (held.player.as_ref())
            .and_then(|player| player.frame.clone())
            .map(ImageSource::Render)
            .or_else(|| {
                self.matching
                    .pictures
                    .ready_at(found.file().path.as_deref(), found.in_file())
                    .map(ImageSource::from)
            });
        // A player's pictures are a pixel or two off the file's shape, so
        // they cover the box: no black edge comes and goes.
        let screen = div()
            .flex_none()
            .w(kit::scaled(width))
            .max_w_full()
            .aspect_ratio(shape)
            .bg(gpui_kit::black())
            .rounded_md()
            .overflow_hidden()
            .children(picture.map(|picture| img(picture).size_full().object_fit(ObjectFit::Cover)));
        let play = kit::icon_button(
            "play-match",
            if playing {
                IconName::Pause
            } else {
                IconName::Play
            },
            tr(
                bardo,
                if playing {
                    Text::ReadingPause
                } else {
                    Text::ReadingPlay
                },
            ),
            kit::Rank::Secondary,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_held(window, cx)));
        let moves = MOVES.map(|(by, icon, says)| {
            kit::icon_button(
                ("move-match", (by + 5_000) as usize),
                icon,
                tr(bardo, says),
                kit::Rank::Quiet,
            )
            .disabled(!found.can_move(by))
            .on_click(
                cx.listener(move |this, _: &ClickEvent, window, cx| this.move_held(by, window, cx)),
            )
        });
        let time = FormField::new(
            tr(bardo, Text::SourceMatchStarts),
            h_flex()
                .flex_wrap()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .w(kit::scaled(TIME_WIDTH))
                        .child(kit::input(&held.starts)),
                )
                .child(h_flex().flex_none().children(moves)),
        )
        .error(held.wrong.map(|wrong| tr(bardo, wrong)));

        let address = found.address();
        let at = bardo.clock(found.at_link().as_secs());
        let moment = v_flex()
            .gap_1()
            .child(
                div()
                    .text_body()
                    .font_semibold()
                    .child(SharedString::from(found.title().to_owned())),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(kit::field_note(
                        bardo.text_with(Text::SourceMatchMoment, &[("at", &at)]),
                        cx,
                    ))
                    .child(
                        kit::link("match-on-youtube", tr(bardo, Text::SourceWatchLink))
                            .on_click(move |_, _, cx| cx.open_url(&address)),
                    ),
            );
        let outside =
            (!plays).then(|| kit::notice(Tone::Warning, tr(bardo, Text::SourceMatchNotInFile), cx));
        let (out, all) = found.left_out();
        let left = (out > 0).then(|| {
            let text = if out == 1 {
                Text::SourceMatchLeftOutOne
            } else {
                Text::SourceMatchLeftOutMany
            };
            let said = bardo.text_with(
                text,
                &[("count", &out.to_string()), ("total", &all.to_string())],
            );
            kit::notice(Tone::Warning, SharedString::from(said), cx)
        });
        let cut = found.cut_short();
        let cut = (cut > 0).then(|| {
            let text = if cut == 1 {
                Text::SourceMatchCutOne
            } else {
                Text::SourceMatchCutMany
            };
            let said = bardo.text_with(text, &[("count", &cut.to_string())]);
            kit::notice(Tone::Warning, SharedString::from(said), cx)
        });
        let silent = (held.player.as_ref())
            .and_then(|player| player.player.error().copied())
            .map(|error| {
                let says = if error == Text::EditorNoSound {
                    Text::EditorNoSound
                } else {
                    Text::ReadingCannotPlay
                };
                kit::note_said(says, bardo, cx)
            });
        let shown = v_flex().gap_2().child(screen).children(silent);
        let controls = v_flex()
            .gap_3()
            .min_w_0()
            .child(moment)
            .child(h_flex().child(play))
            .child(kit::form_field(time, (0, 0), None, cx));
        let body = if is_narrow(window) {
            v_flex().gap_3().child(shown).child(controls)
        } else {
            h_flex()
                .gap_4()
                .items_start()
                .flex_wrap()
                .child(shown)
                .child(controls.flex_1().min_w(kit::scaled(PICTURE.0)))
        };
        let name = h_flex()
            .gap_1()
            .items_center()
            .child(kit::section_heading(tr(bardo, Text::SourceMatchTitle)))
            .child(guide::info(
                bardo,
                "match-info",
                tr(bardo, Text::SourceMatchText),
                guide::refs::HIGHLIGHTS_MATCH,
            ));
        let file = div()
            .text_caption()
            .text_color(cx.theme().muted_foreground)
            .truncate()
            .child(SharedString::from(found.file().name.clone()));
        let notice = self.notice.as_ref().and_then(|notice| match notice {
            Notice::Problem(text) => {
                Some(kit::said(Tone::Danger, *text, bardo, cx).into_any_element())
            }
            _ => None,
        });
        let take = kit::button(
            "take-match",
            tr(bardo, Text::SourceOtherUse),
            kit::lead_if(plays, kit::Lead::Decision),
        )
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.take_held(window, cx)));
        let cancel = kit::button(
            "cancel-match",
            tr(bardo, Text::SourceCancel),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.drop_held(window, cx);
            this.notice = None;
            cx.notify();
        }));
        let bar = kit::save_bar(
            Vec::new(),
            h_flex().gap_2().child(take).child(cancel),
            notice,
            None,
        );
        let said: Vec<AnyElement> = [
            v_flex().gap_1().child(name).child(file).into_any_element(),
            div()
                .text_body()
                .child(tr(bardo, Text::SourceMatchText))
                .into_any_element(),
            body.into_any_element(),
        ]
        .into_iter()
        .chain(outside.map(IntoElement::into_any_element))
        .chain(left.map(IntoElement::into_any_element))
        .chain(cut.map(IntoElement::into_any_element))
        .collect();
        let mut inspector = Inspector::new(Vec::new());
        inspector.body = said;
        inspector.pinned = Some(bar.into_any_element());
        Some(inspector)
    }
}
