//! The fields a person types in: one line ([`input`]) and several
//! ([`text_area`]), the library's own at the interface style's sizes, with
//! what #867 asks of both.
//!
//! - **The words start at one place.** The library sets the words of a text
//!   area in from its frame by itself, and those of a one-line field by the
//!   frame's padding; the kit's padding makes up the difference.
//! - **The placeholder of a text area wraps.** The library draws each of its
//!   lines whole and cuts what the field does not hold.
//! - **A press anywhere on a field puts the caret in it.** The library's frame
//!   takes the focus of a press on its padding for itself: the field looks
//!   ready and no key reaches it.

use bardo_app::bardo_domain::ThemeFamily;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{
    InlineToken, Input, InputContent, InputState, Textarea, TextareaState,
};
use gpui_kit::component::{Sizable as _, Size};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Div, Entity, Font, Hsla, LineFragment, MouseButton, MouseDownEvent, Pixels, Rems,
    SharedString, Window, canvas, div,
};
use unicode_segmentation::UnicodeSegmentation as _;

use super::spoken::label;
use super::{control_class, fixed, reached};
use crate::appearance::{look, tokens};

/// What the library keeps free after the words of a text area, for the caret.
const CARET_ROOM: f32 = 10.;

/// The height of a line in the library's fields.
const LINE: Rems = Rems(1.25);

/// A stock one-line input over `state`, at the style's sizes.
pub fn input(state: &Entity<InputState>) -> LineInput {
    let t = tokens();
    // `Input::h` is the library's own method for a text area's height and
    // does nothing on a one-line input: the height goes through `Styled`,
    // named in full (#394).
    let input = Styled::h(Input::new(state).with_size(control_class()), t.control)
        .px(t.control_pad)
        .text_size(t.body)
        .rounded(t.radius);
    LineInput {
        state: state.clone(),
        input,
        name: None,
        disabled: false,
        read_only: false,
    }
}

/// See [`input`].
#[derive(IntoElement)]
pub struct LineInput {
    state: Entity<InputState>,
    input: Input,
    name: Option<SharedString>,
    disabled: bool,
    read_only: bool,
}

/// The ground of a field that takes no typing. Of one that is off, only
/// under high contrast: the library's is a gray too close to the words' own.
fn off_ground(disabled: bool, read_only: bool, cx: &App) -> Option<Hsla> {
    let high = look(cx).theme.family() == ThemeFamily::HighContrast;
    (read_only || disabled && high).then(|| tokens().sunken)
}

/// Every place a caret can be in `text`: between two letters as they are
/// seen, never inside one written with several characters (an accent typed
/// apart, an emoji with its tone).
fn letter_ends(text: &str) -> impl Iterator<Item = usize> {
    let starts = text.grapheme_indices(true).map(|(at, _)| at);
    starts.chain([text.len()])
}

/// Where a press at `x`, on a one-line field but beside its words, puts the
/// caret: the place between two letters nearest to it.
fn nearest_place(state: &InputState, x: Pixels) -> Option<usize> {
    let text = state.value();
    letter_ends(&text)
        .filter_map(|at| {
            let place = state.range_to_bounds(&(at..at))?.left();
            Some((at, f32::from(place - x).abs()))
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(at, _)| at)
}

impl LineInput {
    /// Called `name`, where no label stands over it. One with neither is
    /// called what its placeholder says.
    pub fn called(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Takes no typing, and looks it.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Takes no typing, while its words are still there to read, to select
    /// and to copy: what is not changed here, rather than not now.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// With a button that empties it while it holds text.
    pub fn cleanable(mut self, cleanable: bool) -> Self {
        self.input = self.input.cleanable(cleanable);
        self
    }

    /// With `prefix` before the words.
    pub fn prefix(mut self, prefix: impl IntoElement) -> Self {
        self.input = self.input.prefix(prefix);
        self
    }

    /// In the library's small class, inside a row of small controls.
    pub fn small(mut self) -> Self {
        self.input = self.input.with_size(Size::Small);
        self
    }
}

impl RenderOnce for LineInput {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = self.state.clone();
        let ground = off_ground(self.disabled, self.read_only, cx);
        let name = self.name.or_else(label);
        #[cfg(test)]
        super::spoken::must_be_called(
            name.is_some() || !self.state.read(cx).presentation().placeholder().is_empty(),
        );
        let field = pressed_anywhere(self.disabled, move |press, window, cx| {
            state.update(cx, |state, cx| {
                // The library places the caret for a press on the words
                // alone: beside them it stayed where it was, at the end.
                let beside = !state.input_bounds().contains(&press.position);
                let places = press.click_count == 1 && !press.modifiers.shift;
                if beside
                    && places
                    && let Some(at) = nearest_place(state, press.position.x)
                {
                    state.set_selected_range(at..at, cx);
                }
                state.focus(window, cx);
            });
        })
        .child(
            self.input
                .disabled(self.disabled)
                .readonly(self.read_only)
                .when_some(name, |input, name| input.aria_label(name))
                .when_some(ground, |input, ground| input.bg(ground)),
        );
        reached(field, &self.state)
    }
}

/// A stock text area over `state`, at the style's sizes. Its height is its
/// lines' (the state says how many).
pub fn text_area(state: &Entity<TextareaState>) -> AreaInput {
    AreaInput {
        state: state.clone(),
        name: None,
        disabled: false,
        read_only: false,
    }
}

/// `text` with each of `words` one piece in it: a line never breaks inside
/// one, and the keyboard goes past and deletes it whole. The text a field
/// gives back is the same.
pub fn whole_words(text: String, words: &[String]) -> InputContent {
    let found: Vec<_> = (words.iter())
        .flat_map(|word| {
            text.match_indices(word.as_str())
                .map(|(at, _)| (at, word.clone()))
        })
        .collect();
    let plain = InputContent::new(text);
    found.into_iter().fold(plain, |content, (at, word)| {
        let range = at..at + word.len();
        // One the library does not take stays the letters it is.
        (content.clone())
            .with_token(range, InlineToken::new(word.clone(), word))
            .unwrap_or(content)
    })
}

/// See [`text_area`].
#[derive(IntoElement)]
pub struct AreaInput {
    state: Entity<TextareaState>,
    name: Option<SharedString>,
    disabled: bool,
    read_only: bool,
}

impl AreaInput {
    /// See [`LineInput::called`].
    pub fn called(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Takes no typing, and looks it.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Takes no typing, while its words are still there to read, to select
    /// and to copy: what is not changed here, rather than not now.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }
}

impl RenderOnce for AreaInput {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens();
        let class = control_class();
        let own = class.input_px();
        let pad = (t.control_pad.to_pixels(t.rem) - own).max(fixed(0.));
        // The frame's outline, its padding and the library's, on both sides.
        let around = 2. * (fixed(1.) + pad + own) + fixed(CARET_ROOM);
        let state = self.state.read(cx);
        let shown = state.presentation().placeholder().clone();
        // An empty field is as high as its placeholder's lines: the library
        // counts those of the text alone.
        let lines = shown.split('\n').count() as f32;
        let whole = state.value().is_empty().then(|| {
            LINE.to_pixels(window.rem_size()) * lines + (class.input_py() + fixed(1.)) * 2.
        });
        // What a screen reader says is the sentence, not its lines.
        let name = (self.name.or_else(label)).unwrap_or_else(|| unwrapped(&shown));
        #[cfg(test)]
        super::spoken::must_be_called(!name.trim().is_empty());
        // The words' own font: what is inherited is known here, and no
        // longer when the field's width is.
        let font = window.text_style().font();
        let area = Textarea::new(&self.state)
            .with_size(class)
            .px(pad)
            .text_size(t.body)
            .rounded(t.radius)
            .aria_label(name)
            .disabled(self.disabled)
            .readonly(self.read_only)
            .token(|token, _, cx| {
                let t = &look(cx).tokens;
                div()
                    .h(token.line_height())
                    .whitespace_nowrap()
                    .text_color(t.accent_text)
                    .when(token.is_selected(), |word| word.bg(cx.theme().selection))
                    .child(token.token().label().clone())
            })
            .when_some(
                off_ground(self.disabled, self.read_only, cx),
                |area, ground| area.bg(ground),
            );
        let (pressed, wrapped) = (self.state.clone(), self.state.clone());
        let field = pressed_anywhere(self.disabled, move |_, window, cx| {
            pressed.update(cx, |state, cx| state.focus(window, cx));
        })
        .relative()
        // The box stretches the field, not the field itself: the library
        // draws the words in a share of a height it has been given.
        .flex()
        .when_some(whole, |field, whole| field.min_h(whole))
        .child(
            canvas(
                move |bounds, window, cx| {
                    wrap_placeholder(&wrapped, bounds.size.width - around, &font, window, cx);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .child(area);
        reached(field, &self.state)
    }
}

/// The box around a field: a press on any part of it runs `focus`, after
/// the library's frame has taken the press for itself.
fn pressed_anywhere(
    disabled: bool,
    focus: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div().w_full().when(!disabled, |field| {
        field.on_mouse_down(MouseButton::Left, focus)
    })
}

/// Breaks the placeholder of `state` into lines that fit `width`, for the
/// next frame. Nothing changes while it is broken so already.
fn wrap_placeholder(
    state: &Entity<TextareaState>,
    width: Pixels,
    font: &Font,
    window: &mut Window,
    cx: &mut App,
) {
    let shown = state.read(cx).presentation().placeholder().clone();
    if shown.is_empty() || width <= fixed(0.) {
        return;
    }
    let size = tokens().body.to_pixels(window.rem_size());
    let mut wrapper = window.text_system().line_wrapper(font.clone(), size);
    let text = unwrapped(&shown);
    let lines = wrapped(&text, |line| {
        wrapper
            .wrap_line(&[LineFragment::text(line)], width)
            .next()
            .map(|end| end.ix)
    });
    if lines != shown.as_ref() {
        let state = state.clone();
        window.defer(cx, move |window, cx| {
            state.update(cx, |state, cx| state.set_placeholder(lines, window, cx));
        });
    }
}

/// Where the kit broke a line: after the space that stays at its end, so
/// the sentence can be put together again when the field changes its width.
const BREAK: &str = " \n";

/// `text` without the breaks [`wrapped`] made.
fn unwrapped(text: &SharedString) -> SharedString {
    if text.contains(BREAK) {
        text.replace(BREAK, " ").into()
    } else {
        text.clone()
    }
}

/// `text` broken between words, where `end` says that a line does (`None`
/// while the rest fits). The breaks it was written with stay, each one
/// starting a line of its own; a word longer than a line stays whole.
fn wrapped(text: &str, mut end: impl FnMut(&str) -> Option<usize>) -> String {
    let mut lines = String::with_capacity(text.len() + 4);
    for (ix, mut rest) in text.split('\n').enumerate() {
        if ix > 0 {
            lines.push('\n');
        }
        while let Some(at) = end(rest) {
            // The library may break after a hyphen or inside a long word.
            let space = rest[..at].rfind(' ').or_else(|| rest.find(' '));
            let Some(space) = space.filter(|space| space + 1 < rest.len()) else {
                break;
            };
            lines.push_str(&rest[..space]);
            lines.push_str(BREAK);
            rest = &rest[space + 1..];
        }
        lines.push_str(rest);
    }
    lines
}

#[cfg(test)]
mod tests {
    use bardo_app::bardo_domain::{Density, UiStyle};
    use gpui_kit::component::v_flex;
    use gpui_kit::{Context, Modifiers, Render, TestAppContext, point};

    use super::super::scaled;
    use super::super::tests::{init, measured, read};
    use super::*;
    use crate::appearance;

    /// A line of ten letters.
    fn ten(line: &str) -> Option<usize> {
        (line.len() > 10).then_some(10)
    }

    #[test]
    fn a_placeholder_breaks_between_words_and_comes_back_whole() {
        let text = "What they always wear, and a scar";
        let lines = wrapped(text, ten);
        assert_eq!(lines, "What they \nalways \nwear, and \na scar");
        assert_eq!(unwrapped(&lines.into()).as_ref(), text);
        assert_eq!(wrapped("Short", ten), "Short");
        // A line it was written with starts the count again (#867).
        let examples = "Apollo\nThe space race";
        let lines = wrapped(examples, ten);
        assert_eq!(lines, "Apollo\nThe space \nrace");
        assert_eq!(unwrapped(&lines.into()).as_ref(), examples);
        // A word no line holds stays whole, first or last.
        assert_eq!(
            wrapped("incomprehensible to all", ten),
            "incomprehensible \nto all"
        );
        assert_eq!(wrapped("an incomprehensible", ten), "an \nincomprehensible");
    }

    const LONG: &str = "The clothes, the hair and the age, and anything that always shows";

    /// A field of one line over one of several, and an empty one whose
    /// placeholder is longer than it is wide.
    struct Fields {
        line: Entity<InputState>,
        area: Entity<TextareaState>,
        empty: Entity<TextareaState>,
        width: f32,
        read_only: bool,
    }

    impl Render for Fields {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let wide = |field: gpui_kit::AnyElement| div().w(scaled(self.width)).child(field);
            v_flex()
                .items_start()
                .gap_4()
                .child(measured(
                    "line",
                    wide(
                        (input(&self.line).called("Line"))
                            .read_only(self.read_only)
                            .into_any_element(),
                    ),
                ))
                .child(measured(
                    "area",
                    wide(
                        (text_area(&self.area).called("Area"))
                            .read_only(self.read_only)
                            .into_any_element(),
                    ),
                ))
                .child(measured(
                    "empty",
                    wide(text_area(&self.empty).called("Empty").into_any_element()),
                ))
        }
    }

    fn fields(cx: &mut TestAppContext) -> (Entity<Fields>, &mut gpui_kit::VisualTestContext) {
        init(cx);
        cx.add_window_view(|window, cx| Fields {
            line: cx.new(|cx| InputState::new(window, cx).default_value("Archives")),
            area: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(2, 6)
                    .default_value("Archives")
            }),
            empty: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(2, 6)
                    .placeholder(LONG)
            }),
            width: 300.,
            read_only: false,
        })
    }

    /// Issue #867: the words of a form start at one place, whatever its
    /// fields hold.
    #[gpui_kit::test]
    fn the_words_of_every_field_start_at_one_place(cx: &mut TestAppContext) {
        let (fields, cx) = fields(cx);
        for style in UiStyle::ALL {
            for density in Density::ALL {
                cx.update(|window, cx| {
                    appearance::restyle(*style, cx);
                    appearance::set_density(density, cx);
                    window.draw(cx).clear(cx);
                });
                let (line, area) = fields.read_with(cx, |fields, cx| {
                    let first = 0..1;
                    (
                        fields.line.read(cx).range_to_bounds(&first).unwrap(),
                        fields.area.read(cx).range_to_bounds(&first).unwrap(),
                    )
                });
                assert_eq!(line.left(), area.left(), "{style:?}, {density:?}");
                let pad = tokens().control_pad.to_pixels(tokens().rem);
                assert!(line.left() >= pad, "{style:?}, {density:?}: {line:?}");
            }
        }
    }

    /// Issue #867: the library focuses its frame, and no key arrived.
    #[gpui_kit::test]
    fn a_press_on_a_fields_padding_types_in_it(cx: &mut TestAppContext) {
        let (fields, cx) = fields(cx);
        cx.update(|window, cx| {
            appearance::restyle(UiStyle::Palco, cx);
            window.draw(cx).clear(cx);
        });
        let edge = |key: &str| {
            let middle = read(&format!("{key}.top")) + read(key) / 2.;
            point(fixed(read(&format!("{key}.left")) + 3.), fixed(middle))
        };
        cx.simulate_click(edge("line"), Modifiers::default());
        cx.simulate_input("1");
        cx.simulate_click(edge("area"), Modifiers::default());
        cx.simulate_input("2");
        let (line, area) = fields.read_with(cx, |fields, cx| {
            (fields.line.read(cx).value(), fields.area.read(cx).value())
        });
        assert!(line.contains('1') && !line.contains('2'), "{line}");
        assert!(area.contains('2') && !area.contains('1'), "{area}");
    }

    /// Issue #1078: within a few pixels of a field's left edge the caret
    /// stayed at the end of its words.
    #[gpui_kit::test]
    fn a_press_beside_the_words_puts_the_caret_by_it(cx: &mut TestAppContext) {
        let (fields, cx) = fields(cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let words = fields.read_with(cx, |fields, cx| {
            let line = fields.line.read(cx);
            let (first, second) = (line.range_to_bounds(&(0..1)), line.range_to_bounds(&(1..2)));
            (first.unwrap().left(), second.unwrap().left())
        });
        let (left, top) = (fixed(read("line.left")), fixed(read("line.top")));
        let height = fixed(read("line"));
        let right = left + scaled(300.).to_pixels(tokens().rem);
        let middle = top + height / 2.;
        let mut press = |x: Pixels, y: Pixels| {
            cx.simulate_click(point(x, y), Modifiers::default());
            fields.read_with(cx, |fields, cx| fields.line.read(cx).cursor())
        };
        assert_eq!(press(left + fixed(3.), middle), 0, "at the left edge");
        assert_eq!(press(right - fixed(3.), middle), 8, "at the right edge");
        // Over the words' line, still on the field.
        assert_eq!(press(words.1, top + fixed(2.)), 1, "above the words");
        assert_eq!(press(words.0, top + fixed(2.)), 0, "above the first");
    }

    /// A letter of two characters has its second at the place the letter
    /// ends: the caret went between them, and what was typed broke it.
    #[test]
    fn a_caret_never_goes_inside_a_letter() {
        let ends = |text| letter_ends(text).collect::<Vec<_>>();
        assert_eq!(ends(""), [0]);
        assert_eq!(ends("Cafe"), [0, 1, 2, 3, 4]);
        assert_eq!(ends("Cafe\u{301}"), [0, 1, 2, 3, 6]);
        assert_eq!(ends("a\u{2764}\u{fe0f}b"), [0, 1, 7, 8]);
        assert_eq!(ends("\u{1f44d}\u{1f3fd}"), [0, 8]);
    }

    /// Issue #1078: what is read only takes no typing, and the app can
    /// still fill it.
    #[gpui_kit::test]
    fn a_read_only_field_keeps_its_words(cx: &mut TestAppContext) {
        let (fields, cx) = fields(cx);
        fields.update(cx, |fields, cx| {
            fields.read_only = true;
            cx.notify();
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        for key in ["line", "area"] {
            let middle = fixed(read(&format!("{key}.top")) + 12.);
            let at = point(fixed(read(&format!("{key}.left")) + 30.), middle);
            cx.simulate_click(at, Modifiers::default());
            cx.simulate_input("1");
        }
        let words = |cx: &mut gpui_kit::VisualTestContext| {
            fields.read_with(cx, |fields, cx| {
                (fields.line.read(cx).value(), fields.area.read(cx).value())
            })
        };
        assert_eq!(words(cx), ("Archives".into(), "Archives".into()));
        cx.update(|window, cx| {
            let fields = fields.read(cx);
            let (line, area) = (fields.line.clone(), fields.area.clone());
            line.update(cx, |line, cx| line.set_value("New", window, cx));
            area.update(cx, |area, cx| area.set_value("New", window, cx));
        });
        assert_eq!(words(cx), ("New".into(), "New".into()));
    }

    /// Issue #867: a placeholder longer than its field wraps, and follows
    /// the field's width.
    #[gpui_kit::test]
    fn a_long_placeholder_wraps_to_its_field(cx: &mut TestAppContext) {
        let (fields, cx) = fields(cx);
        let mut lines = |width: f32| {
            fields.update(cx, |fields, cx| {
                fields.width = width;
                cx.notify();
            });
            cx.run_until_parked();
            let lines = fields.read_with(cx, |fields, cx| {
                fields.empty.read(cx).presentation().placeholder().clone()
            });
            // The field holds them all, and never less than its two rows.
            let least = lines.split('\n').count().max(2) as f32 * 20.;
            assert!(read("empty") >= least, "{lines}: {}", read("empty"));
            assert!(read("empty") < least + 20., "{lines}: {}", read("empty"));
            lines
        };
        let narrow = lines(200.);
        assert!(narrow.contains(BREAK), "{narrow}");
        assert_eq!(unwrapped(&narrow).as_ref(), LONG);
        let wider = lines(400.);
        assert!(wider.lines().count() < narrow.lines().count(), "{wider}");
        assert_eq!(lines(2000.).as_ref(), LONG);
    }
}
