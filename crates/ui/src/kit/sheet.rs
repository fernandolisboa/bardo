//! A long text written on the page itself (#903): the words at the style's
//! reading size in a column of a reading measure, with no frame around
//! them, and parts of the text marked.
//!
//! It is the library's editor and not its text area because only the
//! editor marks ranges of its text; what makes it one for source code is
//! off ([`sheet_state`]), and Tab leaves it as it leaves any field.

use std::ops::Range;
use std::rc::Rc;

use bardo_app::bardo_domain::ThemeFamily;
use gpui_kit::component::input::{
    Copy, Cut, Editor, EditorState, IndentInline, OutdentInline, Paste, RangeDecoration,
    RangeDecorationStyle, SelectAll,
};
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::{
    App, ClipboardItem, Context, Div, Entity, MouseButton, SharedString, Window, div, relative,
};

use super::{TextRoles as _, Tone, reached, scaled, stops};
use crate::appearance::{look, tokens};

/// The longest line of a text that is read, in px at 100%: about seventy
/// letters at the reading size of every style.
const READING_MEASURE: f32 = 640.;

/// The height of a line of it, by the size of its letters.
const LEADING: f32 = 1.7;

/// What a sheet holds: plain text, wrapped, with find and undo.
pub fn sheet_state(window: &mut Window, cx: &mut Context<EditorState>) -> EditorState {
    EditorState::new(window, cx)
        .line_number(false)
        .folding(false)
        .auto_close(false)
        .smart_indent(false)
        .indent_guides(false)
        .soft_wrap(true)
        .scroll_beyond_last_line(Some(0))
        .cursor_surrounding_lines(Some(1))
}

/// What the menu of a press with the other button names.
#[derive(Clone)]
pub struct SheetWords {
    /// What a screen reader calls the text.
    pub name: SharedString,
    pub cut: SharedString,
    pub copy: SharedString,
    pub paste: SharedString,
    pub select_all: SharedString,
}

/// The text of `state` as a sheet: it fills the height it is given and
/// scrolls inside it.
/// `taken` gives a part of it as it goes to the clipboard.
pub fn sheet(
    state: &Entity<EditorState>,
    words: SheetWords,
    taken: impl Fn(Range<usize>, &App) -> String + 'static,
) -> Sheet {
    Sheet {
        state: state.clone(),
        words,
        taken: Rc::new(taken),
    }
}

/// Gives a part of the text as it goes to the clipboard.
type Taken = Rc<dyn Fn(Range<usize>, &App) -> String>;

/// Once the library has put what is selected on the clipboard, puts there
/// what `taken` makes of it. What several carets select stays as it is.
fn take(state: &Entity<EditorState>, taken: &Taken, cx: &mut App) {
    let sheet = state.read(cx);
    let (range, shown) = (sheet.selected_range(), sheet.selected_value());
    if range.is_empty() {
        return;
    }
    let text = taken(range, cx);
    cx.defer(move |cx| {
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        let same = |text: &str| text.replace('\r', "") == shown.replace('\r', "");
        if copied.is_some_and(|copied| same(&copied)) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    });
}

/// See [`sheet`].
#[derive(IntoElement)]
pub struct Sheet {
    state: Entity<EditorState>,
    words: SheetWords,
    taken: Taken,
}

impl RenderOnce for Sheet {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let words = self.words;
        let family = window.text_style().font_family;
        let editor = Editor::new(&self.state)
            .appearance(false)
            .bordered(false)
            .h(relative(1.))
            .font_family(family)
            .text_size(tokens().reading)
            .line_height(relative(LEADING))
            .aria_label(words.name.clone())
            .context_menu(move |menu, _, _| {
                menu.menu(words.cut.clone(), Box::new(Cut))
                    .menu(words.copy.clone(), Box::new(Copy))
                    .menu(words.paste.clone(), Box::new(Paste))
                    .separator()
                    .menu(words.select_all.clone(), Box::new(SelectAll))
            });
        let pressed = self.state.clone();
        let (copied, cut) = (self.state.clone(), self.state.clone());
        let (as_copied, as_cut) = (self.taken.clone(), self.taken);
        let field = div()
            .size_full()
            .text_reading()
            .text_color(look(cx).tokens.text)
            // The library's frame takes a press on its padding for itself.
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                pressed.update(cx, |state, cx| state.focus(window, cx));
            })
            .capture_action(move |_: &Copy, _, cx| take(&copied, &as_copied, cx))
            .capture_action(move |_: &Cut, _, cx| take(&cut, &as_cut, cx))
            // A line of source code is indented by Tab; from a text it goes
            // to the next control, as from every field.
            .capture_action(|_: &IndentInline, window, cx| {
                stops::tab(false, window, cx);
                cx.stop_propagation();
            })
            .capture_action(|_: &OutdentInline, window, cx| {
                stops::tab(true, window, cx);
                cx.stop_propagation();
            })
            .child(editor);
        reached(field, &self.state)
    }
}

/// `range` of a sheet marked in `tone`, stronger where the user is `at` it.
/// Outlined as well as tinted, so it is told by a shape too.
pub fn sheet_mark(range: Range<usize>, tone: Tone, at: bool, cx: &App) -> [RangeDecoration; 2] {
    let (ink, tint) = tone.colors(cx);
    // Under high contrast no outline is faint.
    let whole = at || look(cx).theme.family() == ThemeFamily::HighContrast;
    let outline = if whole { ink } else { ink.opacity(FAINT) };
    [
        RangeDecoration::new(range.clone())
            .with_style(RangeDecorationStyle::Fill)
            .with_color(tint),
        RangeDecoration::new(range)
            .with_style(RangeDecorationStyle::Frame)
            .with_color(outline),
    ]
}

/// How much of the tone's ink the outline of a mark keeps while the user is
/// elsewhere in the text.
const FAINT: f32 = 0.35;

/// The column a sheet and what belongs under it stand in: the reading
/// measure, in the middle of its room.
pub fn reading_column() -> Div {
    v_flex().w_full().max_w(scaled(READING_MEASURE)).mx_auto()
}
