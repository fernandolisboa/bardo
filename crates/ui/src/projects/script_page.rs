//! The Script stage as a page to write on (#903): the script at a reading
//! size, one sentence of narration to a line, with what the checks say
//! beside it. What a note points at is marked in the text: picking the note
//! goes to its place, and the caret in a mark goes to its note. The video's
//! music and its versions in other languages are tabs of the stage.

use std::cell::Cell;
use std::collections::VecDeque;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::ops::Range;
use std::rc::Rc;

use bardo_app::bardo_domain::{
    FindingWeight, Job, JobState, LinedScript, TemplateKind, UnseenKind, breaks_after,
    lined_script, sentence_places, unlined_part, unlined_script,
};
use bardo_app::{BudgetConsent, Control, Text, TourAnchor};
use gpui_kit::component::input::{RangeDecoration, RangeDecorationCollection};
use gpui_kit::component::{StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, Focusable as _, MouseButton, SharedString, Window,
    div, point, px,
};

use super::ProjectsScreen;
use super::PromptShown;
use crate::appearance::look;
use crate::guide;
use crate::icons::Lucide;
use crate::kit::{self, As, SheetWords, Spoken as _, TextRoles as _, Tone};
use crate::layout;
use crate::parts::{Action, EmptyState, Fact, Inspector, InspectorHeading, ScreenParts, Toolbar};
use crate::shell::tr;
use crate::spend::budget_question;

/// How much the stage's tabs say of what waits in each.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TabsSay {
    All,
    /// Not what waits in the open one, which the page says.
    Others,
    /// That something waits in another, by a mark after its name.
    Marks,
}

/// What the Script stage shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum ScriptTab {
    #[default]
    Script,
    Music,
    Languages,
}

impl ScriptTab {
    const ALL: [ScriptTab; 3] = [ScriptTab::Script, ScriptTab::Music, ScriptTab::Languages];

    /// The tab that holds what a tour or a pointer lights; `None` for what
    /// is on every tab or on none.
    fn of(anchor: TourAnchor) -> Option<Self> {
        let TourAnchor::Control(control) = anchor else {
            return None;
        };
        match control {
            Control::MusicPrompt | Control::MusicTrack => Some(ScriptTab::Music),
            Control::ScriptVersions => Some(ScriptTab::Languages),
            Control::ScriptBody
            | Control::ScriptReview
            | Control::ScriptEstimate
            | Control::ScriptActions
            | Control::ScriptClaims
            | Control::ScriptDossierCheck
            | Control::ScriptCheck
            | Control::ScriptDetails => Some(ScriptTab::Script),
            _ => None,
        }
    }
}

/// The checks whose notes point at sentences of the script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Checked {
    Claims,
    Dossier,
    Script,
}

/// A note of a check of the current script: its check, and its place in
/// what the check lists.
pub(super) type NoteKey = (Checked, usize);

/// A note that names a sentence, as the check left it.
#[derive(Debug, Clone, PartialEq)]
struct Pointing {
    key: NoteKey,
    sentence: String,
    /// The place the sentence had among the script's, where it is known.
    was: Option<usize>,
    tone: Tone,
}

/// What the page holds besides the script itself.
#[derive(Default)]
pub(super) struct ScriptPage {
    pub(super) tab: ScriptTab,
    /// Whether the page is open for the user to write the video's first
    /// script on (#983).
    pub(super) writing: bool,
    /// The script as it reads back while nobody types.
    pub(super) saved: String,
    /// The text shown, and where in it the breaks are that are not the
    /// script's.
    shown: SharedString,
    breaks: Vec<usize>,
    /// The breaks of the texts shown before, by the text: undo and redo
    /// bring a text back with the ones it had.
    past: VecDeque<(u64, Vec<usize>)>,
    /// The texts whose edits were discarded, which undo brings back, each
    /// with the saved script the edits were made on.
    discarded: Vec<(u64, String)>,
    /// What a tour or a pointer lit last: its tab opens once.
    lit: Option<TourAnchor>,
    /// The notes that point at a sentence, and where each is in the text;
    /// `None` when its words are gone.
    notes: Vec<Pointing>,
    places: Vec<Option<Range<usize>>>,
    /// The text `places` were found in.
    read: Option<SharedString>,
    /// The note the user is at: its mark holds the caret.
    at: Option<NoteKey>,
    caret: usize,
    /// The caret moved with an edit: its note waits for the places.
    moved: bool,
    marks: Option<RangeDecorationCollection>,
    /// The marks on the text now; `None` after the text was filled again,
    /// which takes them away.
    drawn: Option<Vec<RangeDecoration>>,
    /// Set until the next frame scrolls the note, or the text, into view.
    to_note: Rc<Cell<bool>>,
    to_text: Rc<Cell<bool>>,
    /// Set until the next frame scrolls the question about the cost of the
    /// script into view: in a narrow window its button is far below it.
    pub(super) to_ask: Rc<Cell<bool>>,
    /// Set until the next frame has scrolled the page to the caret's line.
    to_caret: Rc<Cell<Option<CaretMove>>>,
    /// How many frames that has waited for the text to scroll in its sheet.
    waited: Rc<Cell<u8>>,
}

/// How many frames the text may take to scroll to the caret in its sheet.
const SHEET_FRAMES: u8 = 4;

/// What the page goes to the line of the caret after.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CaretMove {
    /// Something was typed there: the whole line comes into sight.
    Typed,
    /// It only moved. A line in sight in part stays where it is, or the
    /// page would move under a press on it.
    Moved,
}

impl ScriptPage {
    /// Another video: nothing of the last one's stays.
    pub(super) fn reset(&mut self) {
        self.tab = ScriptTab::default();
        self.writing = false;
        self.at = None;
        self.moved = false;
        self.past.clear();
        self.discarded.clear();
        self.to_note.set(false);
        self.to_text.set(false);
        self.to_ask.set(false);
        self.to_caret.set(None);
    }

    /// The breaks of the page in `text`, which is the text shown or that
    /// text after an edit.
    fn breaks_in(&self, text: &SharedString) -> Vec<usize> {
        if *text == self.shown {
            return self.breaks.clone();
        }
        let of = hash(text);
        self.past
            .iter()
            .rev()
            .find(|(past, _)| *past == of)
            .map(|(_, breaks)| breaks.clone())
            .unwrap_or_else(|| breaks_after(&self.shown, &self.breaks, text))
    }

    /// Notes that `text` shows, with its `breaks`.
    fn shows(&mut self, text: SharedString, breaks: Vec<usize>) {
        if self.past.len() == PAST {
            self.past.pop_front();
        }
        self.past.push_back((hash(&text), breaks.clone()));
        self.shown = text;
        self.breaks = breaks;
    }

    /// Notes that the edits in `text`, made on the script `over`, are about
    /// to be discarded.
    pub(super) fn discards(&mut self, text: &str, over: String) {
        let of = hash(text);
        self.discarded.retain(|(past, _)| *past != of);
        self.discarded.push((of, over));
    }

    /// The script the edits in `text` were made on, when it is a text that
    /// was discarded.
    fn discarded(&self, text: &str) -> Option<&String> {
        if self.discarded.is_empty() {
            return None;
        }
        let of = hash(text);
        let found = self.discarded.iter().find(|(past, _)| *past == of);
        found.map(|(_, over)| over)
    }

    /// The script was saved: edits brought back from here on are made on
    /// that one.
    pub(super) fn forget_discarded(&mut self) {
        self.discarded.clear();
    }

    /// Where the sentence of note `key` is: `None` for a note that names
    /// none, `Some(None)` when its words are gone from the text.
    fn place(&self, key: NoteKey) -> Option<Option<Range<usize>>> {
        let index = self.notes.iter().position(|note| note.key == key)?;
        self.places.get(index).cloned()
    }

    /// The note whose mark holds `caret`: the one the user is at while it
    /// is one of them.
    fn holding(&self, caret: usize) -> Option<NoteKey> {
        let mut held = self
            .notes
            .iter()
            .zip(&self.places)
            .filter(|(_, place)| {
                place
                    .as_ref()
                    .is_some_and(|place| (place.start..=place.end).contains(&caret))
            })
            .map(|(note, _)| note.key);
        let first = held.next()?;
        Some(
            self.at
                .filter(|at| first == *at || held.any(|key| key == *at))
                .unwrap_or(first),
        )
    }
}

/// How much of the window's height the text takes where the checks are
/// under it: it comes first, and what follows it shows.
const SHEET_SHARE: f32 = 0.45;

/// How many texts the page knows the breaks of: about as many edits can be
/// undone with every sentence back on its line.
const PAST: usize = 500;

fn hash(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// Where the caret at `caret` of `from` stands in `to`, the same words with
/// other breaks between them.
fn caret_kept(from: &str, caret: usize, to: &str) -> usize {
    let before = from[..caret]
        .chars()
        .filter(|char| !char.is_whitespace())
        .count();
    let after_space = from[..caret].ends_with(char::is_whitespace);
    if before == 0 {
        return caret.min(to.len() - to.trim_start().len());
    }
    let mut words = to
        .char_indices()
        .filter(|(_, char)| !char.is_whitespace())
        .skip(before - 1);
    let Some((last, char)) = words.next() else {
        return to.len();
    };
    match words.next() {
        // Where a word was about to start.
        Some((next, _)) if after_space => next,
        _ if after_space => to.len(),
        _ => last + char.len_utf8(),
    }
}

/// What a tab with something to do says after its name.
fn state_of_jobs<'a>(jobs: impl IntoIterator<Item = Option<&'a Job>>) -> Option<Text> {
    let mut said = None;
    for job in jobs.into_iter().flatten() {
        if job.state().is_active() {
            return Some(Text::ScriptTabRunning);
        }
        if job.state() == JobState::Failed {
            said = Some(Text::ScriptTabStopped);
        }
    }
    said
}

impl ProjectsScreen {
    /// The script as it is typed, without the breaks the page made.
    pub(super) fn typed_script(&self, cx: &App) -> String {
        let text = self.editor.read(cx).value();
        unlined_script(&text, &self.page.breaks_in(&text))
    }

    /// A part of the text on the page as the script has it.
    fn script_part(&self, part: Range<usize>, cx: &App) -> String {
        let text = self.editor.read(cx).value();
        unlined_part(&text, &self.page.breaks_in(&text), part)
    }

    /// Whether the editor holds edits that are not saved.
    pub(super) fn script_unsaved(&self, cx: &App) -> bool {
        self.loaded.is_some() && self.typed_script(cx).trim() != self.page.saved.trim()
    }

    /// Notes how the stored script reads on the page, and gives its lines.
    fn note_stored(&mut self) -> SharedString {
        let stored = self.loaded.as_deref().unwrap_or_default();
        let lined = lined_script(stored);
        self.page.saved = stored.to_owned();
        let text = SharedString::from(lined.text);
        self.page.shows(text.clone(), lined.breaks);
        text
    }

    /// Fills the page with the stored script; `undoable` when it takes the
    /// place of edits the user may want back.
    pub(super) fn show_script_text(
        &mut self,
        undoable: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let lined = self.note_stored();
        self.editor.update(cx, |sheet, cx| match undoable {
            true => sheet.replace_all(lined, window, cx),
            false => sheet.set_value(lined, window, cx),
        });
        // As the field holds it, so that only the user makes a difference.
        self.page.saved = self.typed_script(cx);
        self.page.at = None;
        self.page.moved = false;
        self.page.caret = 0;
        self.page.drawn = None;
    }

    /// Puts another text on the page, over the script it was filled with.
    pub(super) fn show_on_page(
        &mut self,
        lined: LinedScript,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = SharedString::from(lined.text);
        self.page.shows(text.clone(), lined.breaks);
        self.editor
            .update(cx, |sheet, cx| sheet.set_value(text, window, cx));
        self.page.drawn = None;
    }

    /// Gives each sentence of the script just saved its line again, with
    /// the caret, what is in sight and the history where they were.
    pub(super) fn line_script_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let lined = self.note_stored();
        self.editor.update(cx, |sheet, cx| {
            let shown = sheet.value();
            if shown == lined {
                return;
            }
            let caret = caret_kept(&shown, sheet.cursor(), &lined);
            let offset = sheet.scroll_offset();
            sheet.replace_all(lined, window, cx);
            sheet.set_selected_range(caret..caret, cx);
            sheet.set_scroll_offset(offset, cx);
        });
        self.page.drawn = None;
        // Not a move of the user's: the page stays where they read it.
        self.page.caret = self.editor.read(cx).cursor();
        Self::reveal_caret(false, window, cx);
    }

    /// Brings the caret into sight once the text is laid out again: the
    /// library looks for it in the lines from before a change, and stops
    /// short when that made the text longer. The page goes along when the
    /// change was `typed`.
    fn reveal_caret(typed: bool, window: &mut Window, cx: &mut Context<Self>) {
        // The first frame lays the text out.
        cx.on_next_frame(window, move |_, window, cx| {
            cx.on_next_frame(window, move |this, _, cx| {
                this.editor.update(cx, |sheet, cx| {
                    let range = sheet.selected_range();
                    if range.is_empty() {
                        sheet.set_selected_range(range, cx);
                    }
                });
                if typed {
                    this.page.to_caret.set(Some(CaretMove::Typed));
                    cx.notify();
                }
            });
        });
    }

    /// Whether nothing over the page says that the script was saved: it is
    /// said under the text, where no line pushes it down, and no longer
    /// once there are newer edits.
    pub(super) fn saved_unsaid(&self, cx: &App) -> bool {
        self.notice == Some(Text::ScriptSaved) && (self.said_on_page() || self.script_unsaved(cx))
    }

    fn said_on_page(&self) -> bool {
        self.page.tab == ScriptTab::Script
            && self.notice == Some(Text::ScriptSaved)
            && self.view.as_ref().is_some_and(|view| view.script.is_some())
    }

    /// The text or the caret changed: the breaks of the page go along, and
    /// the note whose mark the caret is in becomes the current one.
    pub(super) fn follow_caret(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sheet = self.editor.read(cx);
        let (text, caret) = (sheet.value(), sheet.cursor());
        if text != self.page.shown {
            // What the last save refused is not this text.
            self.field_error = None;
            let breaks = self.page.breaks_in(&text);
            let back = self.page.discarded(&text).cloned();
            // More than a letter: a paste, or an undo.
            let much = text.len().abs_diff(self.page.shown.len()) > char::MAX.len_utf8();
            self.page.shows(text.clone(), breaks);
            if much || back.is_some() {
                Self::reveal_caret(true, window, cx);
            }
            self.page.to_caret.set(Some(CaretMove::Typed));
            if !self.script_unsaved(cx) {
                // As saved again, by undo or by hand.
                if self.loaded.is_some() {
                    self.edits_start_here();
                }
            } else {
                if let Some(over) = back {
                    self.edits_are_back(over);
                }
                // With a note the script is written again from the one
                // saved, and waits for the edits: the question about its
                // cost has no answer.
                if self.script_ask.is_some() && !self.typed_script_note(cx).is_empty() {
                    self.script_ask = None;
                    cx.notify();
                }
            }
            self.unsaved.touched();
        }
        if caret == self.page.caret || !self.editor.focus_handle(cx).is_focused(window) {
            return;
        }
        // Selecting all of it goes nowhere: not in the text, nor among
        // the notes.
        let selected = self.editor.read(cx).selected_range();
        if !text.is_empty() && selected == (0..text.len()) {
            return;
        }
        self.page.caret = caret;
        if self.page.to_caret.get().is_none() {
            self.page.to_caret.set(Some(CaretMove::Moved));
            cx.notify();
        }
        if self.page.read.as_ref() == Some(&text) {
            self.come_to_note(cx);
        } else {
            self.page.moved = true;
        }
    }

    /// Makes the note whose mark holds the caret the current one, and
    /// shows it.
    fn come_to_note(&mut self, cx: &mut Context<Self>) {
        let at = self.page.holding(self.page.caret);
        if at != self.page.at {
            self.page.at = at;
            if let Some((Checked::Script, index)) = at {
                self.unfold_note(index);
            }
            self.page.to_note.set(at.is_some());
            cx.notify();
        }
    }

    /// Goes to what note `key` points at, with the keyboard in the text.
    fn go_to_note(&mut self, key: NoteKey, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Some(place)) = self.page.place(key) else {
            return;
        };
        self.page.at = Some(key);
        self.page.caret = place.end;
        self.page.to_text.set(true);
        self.editor.update(cx, |sheet, cx| {
            sheet.focus(window, cx);
            sheet.set_selected_range(place, cx);
        });
        cx.notify();
    }

    /// The notes on the current script that name a sentence of it.
    fn pointing(&self) -> Vec<Pointing> {
        let Some(view) = &self.view else {
            return Vec::new();
        };
        let claims = view
            .claims
            .iter()
            .filter_map(|claims| claims.current.as_ref())
            .flat_map(|check| check.unbacked.iter().enumerate())
            .filter_map(|(index, flag)| {
                Some((
                    (Checked::Claims, index),
                    flag.sentence.clone()?,
                    None,
                    Tone::Warning,
                ))
            });
        let dossier = view
            .dossier_check
            .iter()
            .filter_map(|dossier| dossier.current.as_ref())
            .flat_map(|check| check.flags.iter().enumerate())
            .filter_map(|(index, flag)| {
                Some((
                    (Checked::Dossier, index),
                    flag.sentence.clone()?,
                    None,
                    Tone::Warning,
                ))
            });
        let review = view
            .reviews
            .iter()
            .filter_map(|reviews| reviews.current.review.as_ref())
            .flat_map(|review| &review.open)
            .filter_map(|finding| {
                let (was, sentence) = finding.sentence.clone()?;
                let tone = match finding.weight {
                    FindingWeight::Serious => Tone::Warning,
                    FindingWeight::Minor => Tone::Info,
                };
                Some(((Checked::Script, finding.index), sentence, Some(was), tone))
            });
        claims
            .chain(dossier)
            .chain(review)
            .map(|(key, sentence, was, tone)| Pointing {
                key,
                sentence,
                was,
                tone,
            })
            .collect()
    }

    /// Before the stage is drawn: the tab that holds what a tour lights,
    /// where each note's sentence is by now, and its mark.
    pub(super) fn follow_script(&mut self, cx: &mut Context<Self>) {
        let lit = self.bardo.read(cx).lit_anchor();
        if lit != self.page.lit {
            self.page.lit = lit;
            if let Some(tab) = lit.and_then(ScriptTab::of) {
                self.page.tab = tab;
            }
        }
        let notes = self.pointing();
        let text = self.editor.read(cx).value();
        if self.page.read.as_ref() != Some(&text) || self.page.notes != notes {
            let sentences = (notes.iter()).map(|note| (note.sentence.as_str(), note.was));
            self.page.places = sentence_places(&text, sentences);
            self.page.notes = notes;
            self.page.read = Some(text);
            // The library moved the marks with the edit, not always to
            // where they belong.
            self.page.drawn = None;
            if std::mem::take(&mut self.page.moved) {
                self.come_to_note(cx);
            } else if self.page.at.is_some() {
                self.page.at = self.page.holding(self.page.caret);
            }
        }
        // The one the user is at goes last, over the others.
        let (at, others): (Vec<_>, Vec<_>) = self
            .page
            .notes
            .iter()
            .zip(&self.page.places)
            .filter_map(|(note, place)| Some((note, place.clone()?)))
            .partition(|(note, _)| self.page.at == Some(note.key));
        let marks: Vec<RangeDecoration> = others
            .into_iter()
            .map(|mark| (mark, false))
            .chain(at.into_iter().map(|mark| (mark, true)))
            .flat_map(|((note, place), at)| kit::sheet_mark(place, note.tone, at, cx))
            .collect();
        if self.page.drawn.as_ref() == Some(&marks) {
            return;
        }
        match &self.page.marks {
            Some(collection) => collection.set(marks.clone(), cx),
            None => {
                let collection = self.editor.update(cx, |sheet, cx| {
                    sheet.create_range_decorations_collection(marks.clone(), cx)
                });
                self.page.marks = Some(collection);
            }
        }
        self.page.drawn = Some(marks);
    }

    /// The button of note `key` that goes to its sentence; nothing for a
    /// note with no place in the text.
    pub(super) fn show_in_text(&self, key: NoteKey, cx: &Context<Self>) -> Option<AnyElement> {
        self.page.place(key).flatten()?;
        let (check, index) = key;
        Some(
            kit::icon_button(
                SharedString::from(format!("show-note-{check:?}-{index}")),
                Lucide::TextSearch,
                tr(self.bardo.read(cx), Text::ScriptNoteShow),
                kit::Rank::Quiet,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.go_to_note(key, window, cx);
            }))
            .into_any_element(),
        )
    }

    /// The well of note `key` on the page: a press on it goes to its
    /// sentence, it says when the words are gone, and it stands out while
    /// the user is at it.
    pub(super) fn placed_note(&self, key: NoteKey, well: Div, cx: &Context<Self>) -> AnyElement {
        let Some(place) = self.page.place(key) else {
            return well.into_any_element();
        };
        let (check, index) = key;
        let accent = look(cx).tokens.accent;
        let at = self.page.at == Some(key);
        let gone = place.is_none().then(|| {
            div()
                .text_caption()
                .text_color(look(cx).tokens.text2)
                .child(tr(self.bardo.read(cx), Text::ScriptNoteGone))
        });
        // Under the text the current note is drawn there, in sight of it.
        let beside = !layout::inspector_lies_over(cx);
        well.relative()
            .children(gone)
            .when(at, |well| well.border_color(accent))
            .when(at && beside, |well| {
                well.child(kit::reveal_once(
                    self.page.to_note.clone(),
                    Some(&self.inspector_scroll),
                ))
            })
            .id(SharedString::from(format!("note-{check:?}-{index}")))
            .when(place.is_some(), |well| {
                let show = self.bardo.read(cx).text(Text::ScriptNoteShow);
                well.cursor_pointer().on_press(
                    As::Button,
                    format!("{show} {}", index + 1),
                    cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.go_to_note(key, window, cx);
                    }),
                )
            })
            .debug_selector(move || format!("note-{check:?}-{index}"))
            .into_any_element()
    }

    /// The well of a flag that has nothing else to do: with its button to
    /// the sentence at its end.
    pub(super) fn flag_well(&self, key: NoteKey, said: Div, cx: &Context<Self>) -> AnyElement {
        let row = h_flex()
            .w_full()
            .items_start()
            .gap_2()
            .child(said.flex_1().min_w_0())
            .children(self.show_in_text(key, cx).map(Self::note_acts));
        self.placed_note(key, kit::well(cx).py_2().gap_1().child(row), cx)
    }

    /// What can be done with a note, out of reach of the press that goes to
    /// its sentence.
    pub(super) fn note_acts(acts: impl IntoElement) -> Div {
        div()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(acts)
    }

    /// The tabs of the stage, each with what waits in it, as `say` has room
    /// for it.
    fn script_tabs(&self, say: TabsSay, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let unseen = self.run_ahead.read(cx).holds_unseen(UnseenKind::Music);
        let music = self
            .tracks
            .as_ref()
            .filter(|tracks| tracks.in_review.is_some())
            .map(|_| Text::ScriptTabReview);
        let music = state_of_jobs([
            self.music.as_ref().and_then(|music| music.job.as_ref()),
            self.tracks.as_ref().and_then(|tracks| tracks.job.as_ref()),
        ])
        .or(
            (self.page.tab != ScriptTab::Music && self.music_unsaved(cx))
                .then_some(Text::ScriptTabUnsaved),
        )
        .or(music)
        .or(unseen.then_some(Text::ScriptTabUnseen))
        .or(self.offers_music.then_some(Text::ScriptTabMissing));
        let languages = state_of_jobs([self.versions.as_ref().and_then(|view| view.job.as_ref())]);
        let labels = ScriptTab::ALL.map(|tab| {
            let (name, state) = match tab {
                // On its own tab, *Save* says so.
                ScriptTab::Script => (
                    Text::ScriptTitle,
                    (self.page.tab != tab && self.script_unsaved(cx))
                        .then_some(Text::ScriptTabUnsaved),
                ),
                ScriptTab::Music => (Text::ScriptTabMusic, music),
                ScriptTab::Languages => (Text::ScriptTabLanguages, languages),
            };
            let current = self.page.tab == tab;
            match state.filter(|_| say == TabsSay::All || !current) {
                None => tr(bardo, name),
                Some(_) if say == TabsSay::Marks => format!("{} •", bardo.text(name)).into(),
                Some(state) => bardo
                    .text_with(
                        Text::ScriptTabSays,
                        &[("tab", &bardo.text(name)), ("state", &bardo.text(state))],
                    )
                    .into(),
            }
        });
        kit::segmented(
            "script-tabs",
            labels,
            ScriptTab::ALL.iter().position(|tab| *tab == self.page.tab),
            cx.listener(|this, picked: &usize, _, cx| {
                if let Some(tab) = ScriptTab::ALL.get(*picked)
                    && this.page.tab != *tab
                {
                    this.page.tab = *tab;
                    this.page_scroll.set_offset(point(px(0.), px(0.)));
                    cx.notify();
                }
            }),
            cx,
        )
        .into_any_element()
    }

    /// The Script stage: its tabs, and the one that is open.
    pub(super) fn script_parts(&self, parts: &mut ScreenParts, cx: &mut Context<Self>) {
        parts.scroll = Some(self.page_scroll.clone());
        if self.view.is_none() {
            return;
        }
        let mut tools = Toolbar {
            controls: vec![self.script_tabs(TabsSay::All, cx)],
            shorter: vec![(0, self.script_tabs(TabsSay::Others, cx))],
            barest: vec![(0, self.script_tabs(TabsSay::Marks, cx))],
            ..Toolbar::default()
        };
        let scroll = Some(&self.page_scroll);
        match self.page.tab {
            ScriptTab::Script => self.script_tab(parts, &mut tools, cx),
            ScriptTab::Music => parts.content.extend(self.render_music(cx).map(|music| {
                kit::anchor_in(TourAnchor::Control(Control::MusicPrompt), music, scroll)
                    .debug_selector(|| "music-card".into())
                    .child(kit::reveal_once(self.led_to.music.clone(), scroll))
                    .into_any_element()
            })),
            ScriptTab::Languages => parts.content.extend(self.render_versions(cx)),
        }
        parts.tools = Some(tools);
    }

    /// The script: what waits over it, the text, and the checks beside it.
    fn script_tab(&self, parts: &mut ScreenParts, tools: &mut Toolbar, cx: &mut Context<Self>) {
        let Some(view) = &self.view else {
            return;
        };
        let job = self.render_job(cx);
        let scroll = &self.page_scroll;
        let pending = view
            .script
            .as_ref()
            .and_then(|script| script.pending())
            .map(|new| {
                let note = view.pending_note.as_deref();
                let new = self.render_pending(new.text().as_str(), note, new.generation(), cx);
                kit::anchor_in(
                    TourAnchor::Control(Control::ScriptReview),
                    new,
                    Some(scroll),
                )
                .into_any_element()
            });
        let version_of = self.render_version_of(cx);
        let ask = self.script_ask.as_ref().map(|estimate| {
            div()
                .debug_selector(|| "script-ask".into())
                .relative()
                .child(budget_question(
                    "script-budget",
                    self.bardo.read(cx),
                    estimate,
                    cx,
                    cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.generate(BudgetConsent::Confirmed, window, cx)
                    }),
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.script_ask = None;
                        cx.notify();
                    }),
                ))
                .child(kit::reveal_once(self.page.to_ask.clone(), Some(scroll)))
                .into_any_element()
        });
        let over: Vec<AnyElement> = std::iter::empty()
            .chain(self.render_brief_changed(cx))
            .chain(self.render_edits_on_earlier(cx))
            .chain(version_of)
            .chain(job)
            .chain(ask)
            .collect();
        let Some(script) = view.script.as_ref() else {
            if self.page.writing {
                if !over.is_empty() {
                    let over = kit::reading_column().gap_3().children(over);
                    parts.content.push(over.into_any_element());
                }
                tools.actions = self.own_script_actions(cx);
                parts.fill = Some(self.render_sheet(false, cx));
            } else {
                parts.content.extend(over);
                parts.content.push(self.render_no_script(cx));
            }
            return;
        };
        let bardo = self.bardo.read(cx);
        let current = pending.is_some().then(|| {
            div()
                .text_heading()
                .font_semibold()
                .child(tr(bardo, Text::ScriptCurrent))
                .into_any_element()
        });
        let over: Vec<AnyElement> = over.into_iter().chain(pending).chain(current).collect();
        if !over.is_empty() {
            parts.content.push(
                kit::reading_column()
                    .gap_3()
                    .children(over)
                    .into_any_element(),
            );
        }
        if self.script_unsaved(cx) {
            // *Save* first, as over an empty page.
            tools.actions = vec![self.save_action(cx), self.revert_action(cx)];
        }
        let edited = script.is_edited();
        parts.fill = Some(self.render_sheet(edited, cx));
        parts.inspector = Some(self.script_checks(cx));
    }

    fn revert_action(&self, cx: &Context<Self>) -> Action {
        Action::on(
            "revert-script",
            tr(self.bardo.read(cx), Text::RevertScript),
            kit::Rank::Quiet,
            cx.listener(|this, _: &ClickEvent, window, cx| this.revert(window, cx)),
        )
        // All that shows of it where the bar has no room for its name.
        .icon(Lucide::Undo2)
    }

    fn save_action(&self, cx: &Context<Self>) -> Action {
        Action::on(
            "save-script",
            tr(self.bardo.read(cx), Text::SaveScript),
            kit::Lead::Decision,
            cx.listener(|this, _: &ClickEvent, window, cx| this.save(window, cx)),
        )
    }

    /// Over a script the user is writing: *Save* throughout, which says so
    /// when there is nothing to save, and the way back while there is not.
    /// *Save* comes first: what follows it changes at the first letter, and
    /// must not land where *Save* was.
    fn own_script_actions(&self, cx: &Context<Self>) -> Vec<Action> {
        let leave = match self.script_unsaved(cx) {
            true => self.revert_action(cx),
            false => Action::on(
                "leave-own-script",
                tr(self.bardo.read(cx), Text::ScriptWriteOwnBack),
                kit::Rank::Quiet,
                cx.listener(|this, _: &ClickEvent, window, cx| this.leave_own_script(window, cx)),
            )
            .icon(Lucide::ArrowLeft),
        };
        vec![self.save_action(cx), leave]
    }

    /// Opens the page, empty, for the user to write the script on (#983).
    pub(super) fn write_own_script(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        self.notice = None;
        self.field_error = None;
        self.script_ask = None;
        // Refused before anything is typed, not at *Save*.
        self.error = match self.bardo.read(cx).may_write_script(id) {
            Ok(()) => None,
            Err(error) => Some(error.message()),
        };
        if self.error.is_none() {
            self.page.writing = true;
            self.load(window, cx);
            self.editor.update(cx, |sheet, cx| sheet.focus(window, cx));
        }
        cx.notify();
    }

    /// Back to the ways to a script, with nothing typed.
    fn leave_own_script(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.page.writing = false;
        self.field_error = None;
        self.error = None;
        self.load(window, cx);
        cx.notify();
    }

    /// The text, and under it how long it runs and what else is true of it.
    fn render_sheet(&self, edited: bool, cx: &mut Context<Self>) -> AnyElement {
        let unseen = self
            .run_ahead
            .update(cx, |panel, cx| panel.unseen_mark(UnseenKind::Script, cx));
        let bardo = self.bardo.read(cx);
        // Of the text as it is typed, saved or not (#853).
        let length = self
            .view
            .as_ref()
            .map(|view| (view.pace.of(&self.editor.read(cx).value()), view))
            // An empty page is not a script that runs short.
            .filter(|(length, view)| length.words > 0 || view.script.is_some())
            .map(|(length, _)| length);
        let warning = length
            .as_ref()
            .and_then(|length| bardo.script_length_warning(length))
            .map(|says| kit::notice(Tone::Warning, says, cx).text_caption());
        let saved = self.said_on_page() && !self.script_unsaved(cx);
        let facts = h_flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .debug_selector(|| "script-facts".into())
            .children(length.as_ref().map(|length| {
                kit::fact(
                    &Fact::new(SharedString::from(bardo.script_length_text(length))),
                    cx,
                )
            }))
            .when(edited, |row| {
                row.child(kit::chip(Tone::Info, tr(bardo, Text::ScriptEdited), cx))
            })
            .when(self.script_unsaved(cx), |row| {
                row.child(
                    kit::chip(Tone::Warning, tr(bardo, Text::ScriptUnsaved), cx)
                        .debug_selector(|| "script-unsaved".into()),
                )
            })
            .when(saved, |row| {
                row.child(kit::chip(Tone::Success, tr(bardo, Text::ScriptSaved), cx))
            })
            .children(unseen);
        let page = cx.entity();
        let words = SheetWords {
            name: tr(bardo, Text::ScriptTitle),
            cut: tr(bardo, Text::FieldCut),
            copy: tr(bardo, Text::FieldCopy),
            paste: tr(bardo, Text::FieldPaste),
            select_all: tr(bardo, Text::FieldSelectAll),
        };
        // In a narrow window the notes are under the text, and the one the
        // user is at comes first, in sight of its mark.
        let under = layout::inspector_lies_over(cx);
        let at = under.then(|| self.render_note_at(cx)).flatten();
        kit::reading_column()
            .relative()
            .flex_1()
            .min_h_0()
            .gap_2()
            .child(
                kit::anchor_in(
                    TourAnchor::Control(Control::ScriptBody),
                    kit::sheet(&self.editor, words, move |part, cx| {
                        page.read(cx).script_part(part, cx)
                    }),
                    Some(&self.page_scroll),
                )
                .debug_selector(|| "script-sheet".into())
                .w_full()
                .map(|sheet| match under {
                    // Of one height whatever shows below it, so that a
                    // note that comes up there never covers its sentence.
                    true => sheet
                        .flex_none()
                        .h(kit::scaled(layout::room(cx).height * SHEET_SHARE)),
                    false => sheet.flex_1().min_h_0(),
                }),
            )
            .child(
                v_flex()
                    .w_full()
                    .flex_none()
                    // Under the words, which the sheet sets in by as much.
                    .px_3()
                    .gap_1()
                    .children(self.field_error.map(|error| {
                        kit::notice(Tone::Danger, tr(bardo, Text::ScriptFieldError(error)), cx)
                            .text_caption()
                    }))
                    .child(facts)
                    .children(warning)
                    .children(at),
            )
            .child(kit::reveal_once(
                self.page.to_text.clone(),
                Some(&self.page_scroll),
            ))
            .child(self.reveal_caret_line())
            .into_any_element()
    }

    /// A layer that scrolls the page to the line of the caret after it
    /// moved. The library scrolls the text inside its sheet only, and with
    /// something over the sheet, such as a new version, part of the sheet
    /// is below the window's edge.
    fn reveal_caret_line(&self) -> impl IntoElement + use<> {
        let (pending, sheet) = (self.page.to_caret.clone(), self.editor.clone());
        let scroll = self.page_scroll.clone();
        let waited = self.page.waited.clone();
        gpui_kit::canvas(
            |_, _, _| {},
            // Painted after the text, whose lines are where they are now.
            move |_, _, window, cx| {
                let Some(after) = pending.take() else {
                    return;
                };
                let shown = &sheet;
                let sheet = shown.read(cx);
                if !sheet.focus_handle(cx).is_focused(window) {
                    return;
                }
                let caret = sheet.cursor();
                // The library scrolls the text to the caret as it draws, and
                // only the next frame has its line there. Until then it has
                // no place, or one outside the sheet.
                let room = sheet.input_bounds();
                let slack = kit::fixed(1.);
                let line = sheet.range_to_bounds(&(caret..caret)).filter(|line| {
                    line.top() >= room.top() - slack && line.bottom() <= room.bottom() + slack
                });
                let Some(line) = line else {
                    let frames = waited.get() + 1;
                    if frames < SHEET_FRAMES {
                        waited.set(frames);
                        pending.set(Some(after));
                        let again = frames > 1 && sheet.selected_range().is_empty();
                        let sheet = shown.clone();
                        window.defer(cx, move |window, cx| {
                            // Its scroll stops short when the caret was out
                            // of sight as the text changed.
                            if again {
                                sheet.update(cx, |sheet, cx| {
                                    let at = sheet.selected_range();
                                    sheet.set_selected_range(at, cx);
                                });
                            }
                            window.refresh();
                        });
                    } else {
                        waited.set(0);
                    }
                    return;
                };
                waited.set(0);
                let view = scroll.bounds();
                let hidden = match after {
                    CaretMove::Typed => line.top() < view.top() || line.bottom() > view.bottom(),
                    CaretMove::Moved => line.bottom() <= view.top() || line.top() >= view.bottom(),
                };
                if hidden && crate::tour::scroll_into_view(line, &scroll) {
                    // A refresh asked for while a frame is drawn is dropped.
                    window.on_next_frame(|window, _| window.refresh());
                }
            },
        )
        .absolute()
        .size_0()
    }

    /// The note the user is at, in a few words.
    fn render_note_at(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let (check, index) = self.page.at?;
        let view = self.view.as_ref()?;
        let bardo = self.bardo.read(cx);
        let (tone, what, more): (Tone, SharedString, SharedString) = match check {
            Checked::Claims => {
                let flag = view
                    .claims
                    .as_ref()?
                    .current
                    .as_ref()?
                    .unbacked
                    .get(index)?;
                (
                    Tone::Warning,
                    tr(bardo, Text::ScriptClaimsUnbackedTitle),
                    flag.says.clone().into(),
                )
            }
            Checked::Dossier => {
                let check = view.dossier_check.as_ref()?.current.as_ref()?;
                let flag = check.flags.get(index)?;
                (
                    Tone::Warning,
                    tr(bardo, super::dossier_check::flag_said(flag.flag)),
                    flag.says.clone().into(),
                )
            }
            Checked::Script => {
                let review = view.reviews.as_ref()?.current.review.as_ref()?;
                let finding = review.open.iter().find(|finding| finding.index == index)?;
                let tone = match finding.weight {
                    FindingWeight::Serious => Tone::Warning,
                    FindingWeight::Minor => Tone::Info,
                };
                (
                    tone,
                    finding.what.clone().into(),
                    finding.mend.clone().into(),
                )
            }
        };
        Some(
            kit::well(cx)
                .debug_selector(|| "note-at".into())
                .relative()
                .border_color(look(cx).tokens.accent)
                .child(kit::notice(tone, what, cx))
                .when(!more.trim().is_empty(), |well| {
                    well.child(
                        div()
                            .text_caption()
                            .text_color(look(cx).tokens.text2)
                            .child(more),
                    )
                })
                .child(kit::reveal_once(
                    self.page.to_note.clone(),
                    Some(&self.page_scroll),
                ))
                .into_any_element(),
        )
    }

    /// Beside the text: what the checks say of it, the button that has it
    /// written again, and where it came from.
    fn script_checks(&self, cx: &Context<Self>) -> Inspector {
        let scroll = if layout::inspector_lies_over(cx) {
            &self.page_scroll
        } else {
            &self.inspector_scroll
        };
        let line = look(cx).tokens.border;
        let ruled = |anchor: TourAnchor, element: AnyElement| {
            kit::anchor_in(anchor, element, Some(scroll))
                .w_full()
                .flex_none()
                .pt_3()
                .border_t_1()
                .border_color(line)
                .into_any_element()
        };
        let checks = [
            (
                TourAnchor::Control(Control::ScriptClaims),
                self.render_claims(cx),
            ),
            (
                TourAnchor::Control(Control::ScriptDossierCheck),
                self.render_dossier_check(cx),
            ),
            (
                TourAnchor::Control(Control::ScriptCheck),
                self.render_script_review(cx),
            ),
        ];
        let mut body: Vec<AnyElement> = checks
            .into_iter()
            .filter_map(|(anchor, check)| Some(ruled(anchor, check?)))
            .collect();
        if let Some(view) = &self.view {
            if !self.running() {
                // With a note, the request holds the script it changes too
                // (#854).
                let note = self.typed_script_note(cx);
                let price = view
                    .noted_estimate
                    .as_ref()
                    .filter(|_| !note.is_empty())
                    .unwrap_or(&view.estimate);
                let price = self.script_price(price, cx);
                body.push(ruled(
                    TourAnchor::Control(Control::ScriptActions),
                    self.render_rewrite(&note, price, cx),
                ));
            }
            if let Some(script) = &view.script {
                body.push(ruled(
                    TourAnchor::Control(Control::ScriptDetails),
                    match script.generation() {
                        Some(generation) => self.render_provenance(
                            generation,
                            view.template.body.kind(),
                            PromptShown::Source,
                            cx,
                        ),
                        None => div()
                            .debug_selector(|| "script-own".into())
                            .text_caption()
                            .text_color(look(cx).tokens.text2)
                            .child(tr(self.bardo.read(cx), Text::ScriptOwn))
                            .into_any_element(),
                    },
                ));
            }
        }
        let mut inspector = Inspector::new(body);
        inspector.under = true;
        inspector.scroll = Some(self.inspector_scroll.clone());
        inspector.heading = Some(InspectorHeading {
            title: tr(self.bardo.read(cx), Text::ScriptChecks),
            figure: None,
            marks: Vec::new(),
        });
        inspector
    }

    /// What stands in the script's place until there is one.
    fn render_no_script(&self, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let running = self.running();
        let scroll = Some(&self.page_scroll);
        let view = self.view.as_ref().filter(|_| !running);
        let empty =
            EmptyState::new(Lucide::NotebookText, tr(bardo, Text::ScriptEmpty))
                .why(tr(
                    bardo,
                    if running {
                        Text::ScriptEmptyRunning
                    } else {
                        Text::ScriptEmptyWhy
                    },
                ))
                .controls(view.map(|view| {
                    kit::paid(
                        "generate-script",
                        tr(bardo, Text::GenerateScript),
                        kit::Lead::NextStep,
                        self.script_price(&view.estimate, cx),
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.generate(BudgetConsent::Ask, window, cx)
                    }))
                    .anchor(TourAnchor::Control(Control::ScriptEstimate), scroll)
                    .mark(guide::info(
                        bardo,
                        "generate-script-info",
                        SharedString::from(bardo.text_with(
                            if view.template.body.kind() == TemplateKind::AdScript {
                                Text::GenerateAdScriptHint
                            } else {
                                Text::GenerateScriptHint
                            },
                            &[("n", &view.template.number.to_string())],
                        )),
                        guide::refs::SCRIPT_WRITE,
                    ))
                }))
                .controls(view.filter(|view| view.takes_own).map(|_| {
                    kit::button(
                        "write-own-script",
                        tr(bardo, Text::ScriptWriteOwn),
                        kit::Rank::Secondary,
                    )
                    .on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| this.write_own_script(window, cx),
                    ))
                }));
        kit::anchor_in(
            TourAnchor::Control(Control::ScriptBody),
            kit::empty_state(empty, cx),
            scroll,
        )
        .into_any_element()
    }

    /// The brief changed after the script was written: the user reads the
    /// script against it and keeps it, or writes it again.
    fn render_brief_changed(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let view = self.view.as_ref()?;
        view.brief
            .as_ref()
            .filter(|brief| brief.script_outdated && view.script.is_some())?;
        let bardo = self.bardo.read(cx);
        Some(
            h_flex()
                .flex_wrap()
                .gap_3()
                .items_center()
                .child(
                    kit::notice(Tone::Warning, tr(bardo, Text::ScriptBriefChanged), cx)
                        .flex_1()
                        .min_w_0(),
                )
                .child(
                    kit::button(
                        "keep-script-after-brief",
                        tr(bardo, Text::ScriptKeepAfterBrief),
                        kit::Rank::Secondary,
                    )
                    .on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| this.keep_script_after_brief(window, cx),
                    )),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
impl ProjectsScreen {
    /// Each note that names a sentence, and where its words are.
    pub(super) fn placed_notes(&self) -> Vec<(NoteKey, Option<Range<usize>>)> {
        let keys = self.page.notes.iter().map(|note| note.key);
        keys.zip(self.page.places.iter().cloned()).collect()
    }

    /// What is marked in the text.
    pub(super) fn marked(&self, cx: &App) -> Vec<Range<usize>> {
        let marks = self.page.marks.as_ref();
        marks.map_or_else(Vec::new, |marks| marks.get_ranges(cx))
    }

    pub(super) fn note_at(&self) -> Option<NoteKey> {
        self.page.at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_caret_keeps_its_word_when_the_lines_change() {
        let from = "One. Two. \nThree.";
        let to = "One. \nTwo. \nThree.";
        for (caret, wanted) in [(0, 0), (2, 2), (4, 4), (5, 6), (8, 9), (11, 12), (17, 18)] {
            assert_eq!(caret_kept(from, caret, to), wanted, "{caret}");
        }
        assert_eq!(caret_kept("Ação. É", 8, "Ação. \nÉ"), 9);
        assert_eq!(caret_kept("One. ", 5, "One. "), 5);
        assert_eq!(caret_kept("", 0, ""), 0);
    }
}
