//! Settings › Checks (#878): when Bardo says something about a video
//! before it goes out. Every number is typed, as the other numbers of
//! Settings are: Enter or leaving the field saves the nearest one the
//! check takes.

use bardo_app::bardo_domain::{ExcerptLimit, VideoFormat};
use bardo_app::{AppError, Bardo, Control, Text, TourAnchor};
use gpui_kit::component::h_flex;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, SharedString, Subscription, Window, div};

use super::SettingsScreen;
use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::layout;
use crate::parts::{FieldHint, Form, FormField, FormGroup};
use crate::shell::tr;

/// A number a check compares a video with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CheckNumber {
    /// The share of someone else's material (#444).
    Reuse,
    /// What the excerpts for commentary are compared with (#479); blank is
    /// no limit.
    Excerpt(ExcerptLimit),
    /// The share of the things compared that must repeat (#476).
    Variety,
    /// How many of the channel's last videos are compared.
    LookBack,
    /// How long one picture may stay unchanged (#475).
    Still(VideoFormat),
}

impl CheckNumber {
    const ALL: [CheckNumber; 8] = [
        CheckNumber::Reuse,
        CheckNumber::Excerpt(ExcerptLimit::Length),
        CheckNumber::Excerpt(ExcerptLimit::Share),
        CheckNumber::Excerpt(ExcerptLimit::Commentary),
        CheckNumber::Variety,
        CheckNumber::LookBack,
        CheckNumber::Still(VideoFormat::Short),
        CheckNumber::Still(VideoFormat::Long),
    ];

    /// The saved number as its field shows it; nothing for no limit.
    fn shown(self, bardo: &Bardo) -> String {
        match self {
            CheckNumber::Reuse => bardo.reuse_threshold().percent().to_string(),
            CheckNumber::Excerpt(limit) => bardo
                .excerpt_limits()
                .get(limit)
                .map(|value| value.to_string())
                .unwrap_or_default(),
            CheckNumber::Variety => bardo.variety_threshold().percent().to_string(),
            CheckNumber::LookBack => bardo.variety_look_back().videos().to_string(),
            CheckNumber::Still(format) => bardo.still_limits().of(format).seconds().to_string(),
        }
    }

    /// What `typed` asks for: `None` when it is no number, and
    /// `Some(None)` for a blank field that means no limit.
    fn read(self, typed: &str) -> Option<Option<i64>> {
        match (self, typed.trim()) {
            (CheckNumber::Excerpt(_), "") => Some(None),
            (_, typed) => typed.parse().ok().map(Some),
        }
    }

    /// Saves the nearest number to `value` the check takes; no value is no
    /// limit, for an excerpt.
    fn save(self, bardo: &mut Bardo, value: Option<i64>) -> Result<(), AppError> {
        match (self, value) {
            (CheckNumber::Excerpt(limit), value) => bardo.set_excerpt_limit(limit, value),
            (_, None) => Ok(()),
            (CheckNumber::Reuse, Some(value)) => bardo.set_reuse_threshold(value),
            (CheckNumber::Variety, Some(value)) => bardo.set_variety_threshold(value),
            (CheckNumber::LookBack, Some(value)) => bardo.set_variety_look_back(value),
            (CheckNumber::Still(format), Some(value)) => bardo.set_still_limit(format, value),
        }
    }

    fn label(self) -> Text {
        match self {
            CheckNumber::Reuse => Text::SettingsReuseThreshold,
            CheckNumber::Excerpt(limit) => Text::SettingsExcerptLimit(limit),
            CheckNumber::Variety => Text::SettingsVarietyThreshold,
            CheckNumber::LookBack => Text::SettingsVarietyLookBack,
            CheckNumber::Still(VideoFormat::Short) => Text::SettingsPacingShort,
            CheckNumber::Still(VideoFormat::Long) => Text::SettingsPacingLong,
        }
    }

    /// What the number counts, after its field.
    fn unit(self, bardo: &Bardo) -> SharedString {
        match self {
            CheckNumber::Reuse
            | CheckNumber::Variety
            | CheckNumber::Excerpt(ExcerptLimit::Share | ExcerptLimit::Commentary) => "%".into(),
            CheckNumber::LookBack => tr(bardo, Text::SettingsVarietyLookBackUnit),
            CheckNumber::Excerpt(ExcerptLimit::Length) | CheckNumber::Still(_) => {
                tr(bardo, Text::SettingsChecksSeconds)
            }
        }
    }

    fn not_saved(self) -> Text {
        match self {
            CheckNumber::Reuse => Text::SettingsReuseThresholdNotSaved,
            CheckNumber::Excerpt(_) => Text::SettingsExcerptsNotSaved,
            CheckNumber::Variety | CheckNumber::LookBack => Text::SettingsVarietyNotSaved,
            CheckNumber::Still(_) => Text::SettingsPacingNotSaved,
        }
    }
}

/// The tab's fields.
pub(super) struct CheckFields {
    inputs: Vec<(CheckNumber, Entity<InputState>)>,
    /// The number the last change could not save.
    failed: Option<CheckNumber>,
}

impl CheckFields {
    pub(super) fn new(
        bardo: &Entity<Bardo>,
        subscriptions: &mut Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<SettingsScreen>,
    ) -> Self {
        let inputs = CheckNumber::ALL
            .into_iter()
            .map(|number| {
                let shown = number.shown(bardo.read(cx));
                let input = cx.new(|cx| InputState::new(window, cx).default_value(shown));
                subscriptions.push(cx.subscribe_in(
                    &input,
                    window,
                    move |this, _, event: &InputEvent, window, cx| {
                        if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                            this.save_check_number(number, window, cx);
                        }
                    },
                ));
                (number, input)
            })
            .collect();
        Self {
            inputs,
            failed: None,
        }
    }

    pub(super) fn input(&self, number: CheckNumber) -> &Entity<InputState> {
        let (_, input) = self
            .inputs
            .iter()
            .find(|(of, _)| *of == number)
            .expect("a field per number");
        input
    }

    /// The fields follow a change made elsewhere (an imported settings
    /// file); one being typed in is left alone.
    pub(super) fn follow(
        &self,
        bardo: &Entity<Bardo>,
        window: &mut Window,
        cx: &mut Context<SettingsScreen>,
    ) {
        for (number, input) in &self.inputs {
            if kit::holds_focus(input, window, cx) {
                continue;
            }
            show(input, number.shown(bardo.read(cx)), window, cx);
        }
    }

    /// The blank excerpt fields say that blank is no limit, in the
    /// interface language.
    pub(super) fn relabel(
        &self,
        bardo: &Entity<Bardo>,
        window: &mut Window,
        cx: &mut Context<SettingsScreen>,
    ) {
        let no_limit = tr(bardo.read(cx), Text::SettingsExcerptsNoLimit);
        for (number, input) in &self.inputs {
            if matches!(number, CheckNumber::Excerpt(_)) {
                input.update(cx, |input, cx| {
                    input.set_placeholder(no_limit.clone(), window, cx)
                });
            }
        }
    }
}

fn show(
    input: &Entity<InputState>,
    shown: String,
    window: &mut Window,
    cx: &mut Context<SettingsScreen>,
) {
    if *input.read(cx).value() != *shown {
        input.update(cx, |input, cx| input.set_value(shown, window, cx));
    }
}

impl SettingsScreen {
    /// Saves what was typed and shows what was saved; anything that is no
    /// number shows the saved one again.
    fn save_check_number(
        &mut self,
        number: CheckNumber,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = self.checks.input(number).clone();
        let typed = input.read(cx).value();
        let saved = number.shown(self.bardo.read(cx));
        if *typed == *saved {
            // Typed back to what is saved: nothing is left unsaved.
            if self.checks.failed == Some(number) {
                self.checks.failed = None;
                cx.notify();
            }
            return;
        }
        if let Some(value) = number.read(&typed) {
            let result = self.bardo.update(cx, |bardo, cx| {
                let result = number.save(bardo, value);
                cx.notify();
                result
            });
            self.checks.failed = result.is_err().then_some(number);
        }
        show(&input, number.shown(self.bardo.read(cx)), window, cx);
        cx.notify();
    }

    fn check_field(&self, number: CheckNumber, cx: &Context<Self>) -> FormField {
        let bardo = self.bardo.read(cx);
        // Wide enough for the placeholder of a field that may be blank.
        let input = match number {
            CheckNumber::Excerpt(_) => div().w(kit::scaled(104.)),
            _ => div().w_20(),
        };
        FormField::new(
            tr(bardo, number.label()),
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    input
                        .flex_none()
                        .child(kit::input(self.checks.input(number))),
                )
                .child(div().min_w_0().text_body().child(number.unit(bardo))),
        )
        .failed((self.checks.failed == Some(number)).then(|| tr(bardo, number.not_saved())))
    }

    pub(super) fn render_checks(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let group = |name: Text, note: Text, section, anchor, numbers: &[CheckNumber]| {
            FormGroup::new(tr(bardo, name))
                .more(guide::more(bardo, section))
                .note(FieldHint::always(tr(bardo, note)))
                .fields(numbers.iter().map(|number| self.check_field(*number, cx)))
                .anchor(anchor)
        };
        let groups = vec![
            group(
                Text::SettingsReuse,
                Text::SettingsReuseThresholdHint,
                guide::refs::CHECKS_REUSE,
                TourAnchor::Control(Control::SettingsReuse),
                &[CheckNumber::Reuse],
            ),
            group(
                Text::SettingsExcerpts,
                Text::SettingsExcerptsHint,
                guide::refs::CHECKS_EXCERPTS,
                TourAnchor::Control(Control::SettingsExcerpts),
                &ExcerptLimit::ALL.map(CheckNumber::Excerpt),
            ),
            group(
                Text::SettingsVariety,
                Text::SettingsVarietyHint,
                guide::refs::CHECKS_VARIETY,
                TourAnchor::Control(Control::SettingsVariety),
                &[CheckNumber::Variety, CheckNumber::LookBack],
            ),
            group(
                Text::SettingsPacing,
                Text::SettingsPacingHint,
                guide::refs::CHECKS_PACING,
                TourAnchor::Control(Control::SettingsPacing),
                &[
                    CheckNumber::Still(VideoFormat::Short),
                    CheckNumber::Still(VideoFormat::Long),
                ],
            ),
        ];
        // Said once, for every number under it.
        let rules = kit::notice(Tone::Neutral, tr(bardo, Text::SettingsChecksNote), cx);
        kit::form(
            Form {
                heading: None,
                notices: vec![rules.into_any_element()],
                groups,
            },
            layout::page_form_columns(cx),
            Some(&self.scroll),
            cx,
        )
        .into_any_element()
    }
}
