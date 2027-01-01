//! The bin's *Text and rhythm* (#713): what goes over a highlight's picture
//! and what is left out of its cut, switched on and off on the cut itself.
//! Every switch is one edit, undone like any other. The rules live in
//! `bardo_domain::touches`; what each one is made with, in `bardo_app`. For a
//! narrated video the tab holds the opening line alone (#863).

use bardo_app::bardo_domain::{
    ContentLanguage, OpeningLine, Timeline, TouchChoice, Touches, WordList,
};
use bardo_app::{Bardo, EditAction, Editor, EditorError, EditorView, Text};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, Entity, FontWeight, PathPromptOptions, SharedString,
    Subscription, Task, Window, div, px,
};

use super::tokens::*;
use super::{Click, EditorScreen, bin_width, color, icon, label, short_duration, tool_button};
use crate::kit::{self, Scrolls as _, Ways, grouped, press_on};
use crate::shell::tr;
use crate::touches::WordField;

/// What the panel holds between two draws.
pub(super) struct TouchesForm {
    line: Entity<InputState>,
    /// The line the field was given last.
    shown_line: Option<String>,
    /// The line in the captions' other language, and what its field was
    /// given last; `None` while the line shows as written.
    translated: Entity<InputState>,
    shown_translated: Option<String>,
    masked: WordField,
    fillers: WordField,
    dialog: Option<Task<()>>,
}

impl TouchesForm {
    pub(super) fn new(window: &mut Window, cx: &mut Context<EditorScreen>) -> Self {
        Self {
            line: cx.new(|cx| InputState::new(window, cx)),
            shown_line: None,
            translated: cx.new(|cx| InputState::new(window, cx)),
            shown_translated: None,
            masked: WordField::new(window, cx),
            fillers: WordField::new(window, cx),
            dialog: None,
        }
    }

    /// Saves each field on Enter and when it loses the focus.
    pub(super) fn subscribe(&self, cx: &mut Context<EditorScreen>) -> [Subscription; 4] {
        [
            &self.line,
            &self.translated,
            &self.masked.input,
            &self.fillers.input,
        ]
        .map(|input| {
            cx.subscribe(input, |this, _, event, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.keep_typed(cx);
                }
            })
        })
    }

    /// Whether the keys typed are one of its fields'.
    pub(super) fn is_typing(&self, window: &Window, cx: &gpui_kit::App) -> bool {
        use gpui_kit::Focusable as _;
        self.line.focus_handle(cx).is_focused(window)
            || self.translated.focus_handle(cx).is_focused(window)
            || self.masked.is_focused(window, cx)
            || self.fillers.is_focused(window, cx)
    }
}

/// The touches of the cut in hand; none for one that takes none.
fn touches(editor: Option<&Editor>) -> Option<&Touches> {
    let view = editor?.view();
    let timeline = view.timeline.as_ref()?;
    view.takes_an_opening_line().then(|| timeline.touches())
}

/// What the opening line says in the captions' other language, where it
/// shows in it.
fn translated_opening(editor: Option<&Editor>) -> Option<String> {
    let timeline = editor?.view().timeline.as_ref()?;
    timeline.translated_opening().map(str::to_owned)
}

impl EditorScreen {
    /// Puts what the cut has in the fields when it changed: an undo changes
    /// it too.
    pub(super) fn sync_touches(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(now) = touches(self.editor.as_ref()).cloned() else {
            return;
        };
        let translated = translated_opening(self.editor.as_ref());
        let form = &mut self.touches;
        if form.shown_translated != translated {
            if let Some(says) = &translated {
                form.translated.update(cx, |input, cx| {
                    input.set_value(says.clone(), window, cx);
                });
            }
            form.shown_translated = translated;
        }
        if form.shown_line.as_ref() != Some(&now.line) {
            form.line.update(cx, |input, cx| {
                input.set_value(now.line.clone(), window, cx);
            });
            form.shown_line = Some(now.line);
        }
        if let Some(words) = &now.masked {
            form.masked.show_words(WordList::Masked, words, window, cx);
        }
        if let Some(words) = &now.fillers {
            let list = WordList::Fillers(now.language);
            form.fillers.show_words(list, words, window, cx);
        }
    }

    /// Makes `change` to the cut, and says why when it is not made.
    fn touch(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&Bardo, &mut Editor) -> Result<(), EditorError>,
    ) {
        let Self { bardo, editor, .. } = self;
        if let Some(editor) = editor.as_mut() {
            self.error = change(bardo.read(cx), editor)
                .err()
                .map(|error| error.message());
            cx.notify();
        }
    }

    fn choose(&mut self, cx: &mut Context<Self>, set: impl FnOnce(&mut TouchChoice)) {
        // What is still being typed is the cut's before the switch is.
        self.keep_typed(cx);
        let Some(mut choice) = touches(self.editor.as_ref()).map(Touches::choice) else {
            return;
        };
        set(&mut choice);
        self.touch(cx, |bardo, editor| bardo.choose_touches(editor, &choice));
    }

    /// Keeps the line and the lists as typed, on the cut and, for a list,
    /// for the highlights to come.
    fn keep_typed(&mut self, cx: &mut Context<Self>) {
        let typed = self.touches.line.read(cx).value();
        if (self.touches.shown_line.as_ref()).is_some_and(|shown| typed.as_ref() != shown.as_str())
        {
            // Shown again as it was kept.
            self.touches.shown_line = None;
            self.touch(cx, |bardo, editor| bardo.set_opening_line(editor, &typed));
        }
        let typed = self.touches.translated.read(cx).value();
        if (self.touches.shown_translated.as_ref())
            .is_some_and(|shown| typed.as_ref() != shown.as_str())
        {
            self.touches.shown_translated = None;
            self.touch(cx, |bardo, editor| {
                bardo.set_translated_opening(editor, &typed)
            });
        }
        let bardo = self.bardo.read(cx);
        let form = &mut self.touches;
        for kept in [form.masked.keep(bardo, cx), form.fillers.keep(bardo, cx)] {
            self.take_list(kept, cx);
        }
    }

    fn take_list(&mut self, kept: Result<Option<WordList>, Text>, cx: &mut Context<Self>) {
        match kept {
            Ok(None) => {}
            Ok(Some(list)) => self.touch(cx, |bardo, editor| bardo.take_word_list(editor, list)),
            Err(error) => {
                self.error = Some(error);
                cx.notify();
            }
        }
    }

    fn restore_fillers(&mut self, cx: &mut Context<Self>) {
        let kept = self.touches.fillers.restore(self.bardo.read(cx));
        self.take_list(kept, cx);
    }

    /// Switches the mark: on, with the channel's picture, which is asked for
    /// when it has none.
    fn switch_mark(&mut self, cx: &mut Context<Self>) {
        let Some(on) = touches(self.editor.as_ref()).map(|touches| touches.mark.is_some()) else {
            return;
        };
        let has = self.channel_in_hand().is_some_and(|channel| {
            matches!(self.bardo.read(cx).channel_mark(channel), Ok(Some(_)))
        });
        if on || has {
            self.choose(cx, |choice| choice.mark = !on);
        } else {
            self.choose_mark(cx);
        }
    }

    fn channel_in_hand(&self) -> Option<bardo_app::bardo_domain::ChannelId> {
        self.editor.as_ref()?.view().project.channel
    }

    /// Asks for the picture that is the channel's mark from now on, and puts
    /// it on the cut.
    fn choose_mark(&mut self, cx: &mut Context<Self>) {
        let Some(channel) = self.channel_in_hand() else {
            return;
        };
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(self.bardo.read(cx), Text::TouchesMarkChoose)),
        });
        self.touches.dialog = Some(cx.spawn(async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update(cx, |this, cx| {
                this.touches.dialog = None;
                let path = match chosen {
                    Ok(Ok(Some(paths))) => paths.into_iter().next(),
                    Ok(Err(_)) => {
                        this.error = Some(Text::FileDialogFailed);
                        None
                    }
                    Ok(Ok(None)) | Err(_) => None,
                };
                if let Some(path) = path {
                    match this.bardo.read(cx).set_channel_mark(channel, &path) {
                        Ok(()) => {
                            let on = touches(this.editor.as_ref())
                                .is_some_and(|touches| touches.mark.is_some());
                            if on {
                                this.touch(cx, |bardo, editor| bardo.take_channel_mark(editor));
                            } else {
                                this.choose(cx, |choice| choice.mark = true);
                            }
                        }
                        Err(error) => this.error = Some(error.message()),
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn render_touches(
        &self,
        tabs: AnyElement,
        view: &EditorView,
        cx: &Context<Self>,
    ) -> AnyElement {
        let column = v_flex()
            .w(px(bin_width(cx)))
            .flex_none()
            .h_full()
            .border_r_1()
            .border_color(color(HAIRLINE))
            .bg(color(PANEL))
            .child(tabs);
        let Some(timeline) = &view.timeline else {
            return column.into_any_element();
        };
        let bardo = self.bardo.read(cx);
        let touches = timeline.touches();
        let choice = touches.choice();
        let hint = |text: Text| hint(tr(bardo, text));
        let row = |id: &'static str, name: Text, on: bool, set: fn(&mut TouchChoice, bool)| {
            let click: Click =
                std::rc::Rc::new(move |this, cx| this.choose(cx, |choice| set(choice, !on)));
            self.switch(id, tr(bardo, name), on, click, cx)
        };
        let block = || v_flex().gap_1();
        let narrated = !timeline.is_tied();
        let off = choice.opening == OpeningLine::Off;
        let blank = touches.line.trim().is_empty();
        let shown = timeline.shown_opening_line();
        // Said of a narrated video alone: a highlight's list of covered words
        // is on this same tab.
        let covered = (narrated && !off && shown != touches.line.trim())
            .then(|| bardo.text_with(Text::TouchesLineCovered, &[("line", &shown)]));

        // The language it shows in, when that is another (#718).
        let translated = (timeline.translated_opening())
            .and(timeline.captions().target())
            .map(|language| {
                let language = bardo.text(Text::ContentLanguageName(language));
                bardo.text_with(Text::EditorCaptionTranslation, &[("language", &language)])
            });
        let line = v_flex()
            .gap_1()
            .child(label(tr(bardo, Text::TouchesOpening), TEXT_2).whitespace_normal())
            .child(grouped(
                Ways::Both,
                h_flex().flex_wrap().gap_1().children(
                    OpeningLine::ALL.into_iter().enumerate().map(|(ix, one)| {
                        tool_button(
                            ("touches-opening", ix),
                            tr(bardo, Text::TouchesOpeningChoice(one)),
                            true,
                            choice.opening == one,
                        )
                        .chosen(choice.opening == one)
                        .child(tr(bardo, Text::TouchesOpeningChoice(one)))
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| {
                                this.choose(cx, |choice| choice.opening = one)
                            },
                        ))
                    }),
                ),
            ))
            // Without a line there is nothing to switch on yet but the field.
            .when(narrated && off && blank, |block| {
                block
                    .child(field(tr(bardo, Text::TouchesOpening), &self.touches.line))
                    .child(hint(Text::TouchesLineOff))
            })
            .when(!off, |block| {
                block
                    .child(field(tr(bardo, Text::TouchesOpening), &self.touches.line))
                    .when(blank, |block| block.child(hint(Text::TouchesLineEmpty)))
                    .when_some(covered, |block, covered| {
                        block.child(self::hint(covered.into()))
                    })
                    .when(timeline.opening_repeats_a_caption(), |block| {
                        block.child(hint(Text::TouchesLineRepeats))
                    })
                    .when(view.opening_meets_text(), |block| {
                        block.child(hint(Text::TouchesLineOverText))
                    })
                    .when_some(translated, |block, named| {
                        block
                            .child(label(SharedString::from(named.clone()), TEXT_2))
                            .child(field(named.into(), &self.touches.translated))
                            .child(hint(Text::TouchesLineTranslationHint))
                    })
            });

        if narrated {
            let text = section(tr(bardo, Text::TouchesText)).child(line);
            return column
                .child(
                    v_flex()
                        .id("touches")
                        .flex_1()
                        .min_h_0()
                        .scrolls_y()
                        .child(v_flex().p_3().child(text)),
                )
                .into_any_element();
        }

        let own = view.project.channel.is_some();
        let mark: Click = std::rc::Rc::new(|this, cx| this.switch_mark(cx));
        let marks = block()
            .child(self.switch(
                "touches-mark",
                tr(bardo, Text::TouchesMark),
                choice.mark,
                mark,
                cx,
            ))
            .when(choice.mark, |block| {
                let free = self.touches.dialog.is_none();
                block.child(
                    h_flex().child(
                        tool_button(
                            "touches-mark-change",
                            tr(bardo, Text::TouchesMarkChange),
                            free,
                            false,
                        )
                        .border_1()
                        .border_color(color(OUTLINE))
                        .child(tr(bardo, Text::TouchesMarkChange))
                        .when(free, |button| {
                            button.on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| this.choose_mark(cx)),
                            )
                        }),
                    ),
                )
            });
        let text = section(tr(bardo, Text::TouchesText))
            .child(line)
            .child(
                block()
                    .child(row(
                        "touches-bar",
                        Text::TouchesProgressBar,
                        choice.progress_bar,
                        |choice, on| choice.progress_bar = on,
                    ))
                    .child(hint(Text::TouchesProgressBarHint)),
            )
            .when(own, |section| {
                section
                    .child(marks)
                    .child(
                        block()
                            .child(row(
                                "touches-end-card",
                                Text::TouchesEndCard,
                                choice.end_card,
                                |choice, on| choice.end_card = on,
                            ))
                            .child(hint(Text::TouchesEndCardHint)),
                    )
                    .when(choice.mark || choice.end_card, |section| {
                        section.child(hint(Text::TouchesTikTok))
                    })
            })
            .when(!own, |section| section.child(hint(Text::TouchesNoChannel)))
            .child(
                block()
                    .child(row(
                        "touches-masks",
                        Text::TouchesMasks,
                        choice.masks,
                        |choice, on| choice.masks = on,
                    ))
                    .child(hint(Text::TouchesMasksHint))
                    .when(choice.masks, |block| {
                        block.child(self.touches_list(&self.touches.masked, None, cx))
                    }),
            );

        let can_open = timeline.can_open_on_strongest();
        let strongest = if can_open || choice.strongest {
            block()
                .child(row(
                    "touches-strongest",
                    Text::TouchesStrongest,
                    choice.strongest,
                    |choice, on| choice.strongest = on,
                ))
                .child(hint(Text::TouchesStrongestHint))
        } else {
            block()
                .child(label(tr(bardo, Text::TouchesStrongest), TEXT_3).whitespace_normal())
                .child(hint(Text::TouchesStrongestNone))
        };
        let rhythm = section(tr(bardo, Text::TouchesRhythm))
            .child(
                block()
                    .child(row(
                        "touches-pauses",
                        Text::TouchesPauses,
                        choice.pauses,
                        |choice, on| choice.pauses = on,
                    ))
                    .child(hint(Text::TouchesPausesHint)),
            )
            .child(
                block()
                    .child(row(
                        "touches-fillers",
                        Text::TouchesFillers,
                        choice.fillers,
                        |choice, on| choice.fillers = on,
                    ))
                    .child(hint(Text::TouchesFillersHint))
                    .when(choice.fillers, |block| {
                        let language = Some(touches.language);
                        block.child(self.touches_list(&self.touches.fillers, language, cx))
                    }),
            )
            .child(strongest);

        let framing = section(tr(bardo, Text::TouchesFrame))
            .child(
                block()
                    .child(row(
                        "touches-two-windows",
                        Text::TouchesTwoWindows,
                        choice.two_windows,
                        |choice, on| choice.two_windows = on,
                    ))
                    .child(hint(Text::TouchesTwoWindowsHint)),
            )
            .child(
                block()
                    .child(row(
                        "touches-closer",
                        Text::TouchesCloser,
                        choice.closer,
                        |choice, on| choice.closer = on,
                    ))
                    .child(hint(Text::TouchesCloserHint))
                    .when(choice.closer, |block| {
                        block.child(self.closer_lines(timeline, cx))
                    }),
            );

        column
            .child(
                v_flex().id("touches").flex_1().min_h_0().scrolls_y().child(
                    v_flex()
                        .p_3()
                        .gap_4()
                        .child(text)
                        .child(rhythm)
                        .child(framing),
                ),
            )
            .into_any_element()
    }

    /// The lines the window comes closer in (#717): going to each, leaving
    /// it out, and taking in the one at the playhead.
    fn closer_lines(&self, timeline: &Timeline, cx: &Context<Self>) -> Div {
        let bardo = self.bardo.read(cx);
        let mono = cx.theme().mono_font_family.clone();
        let block = v_flex().gap_1().pt_1();
        if !timeline.says_anything() {
            return block.child(hint(tr(bardo, Text::TouchesCloserNobody)));
        }
        let lines = timeline.closer_lines();
        let here = (self.editor.as_ref())
            .and_then(|editor| timeline.line_at(editor.playhead()))
            .filter(|line| !timeline.is_closer_in(*line));
        // What was left out of the cut is not said in it.
        let played: Vec<_> = lines
            .into_iter()
            .filter_map(|line| Some((line, timeline.line_plays_at(line)?)))
            .collect();
        let none = played.is_empty();
        let rows = played.into_iter().enumerate().map(|(ix, (line, at))| {
            h_flex()
                .gap_1()
                .items_start()
                .child(
                    press_on(h_flex(), ("closer-line", ix), timeline.line_text(line))
                        .ringed(color(TEXT), px(4.))
                        .flex_1()
                        .min_w_0()
                        .gap_2()
                        .px_1()
                        .py_0p5()
                        .items_start()
                        .rounded(px(4.))
                        .cursor_pointer()
                        .hover(|style| style.bg(color(RAISED_HOVER)))
                        .child(
                            label(short_duration(at), TEXT_3)
                                .font_family(mono.clone())
                                .min_w(px(44.))
                                .flex_none(),
                        )
                        .child(
                            label(timeline.line_text(line), TEXT_2)
                                .whitespace_normal()
                                .min_w_0()
                                .flex_1()
                                .line_clamp(4)
                                .text_ellipsis(),
                        )
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.seek_into_view(at, cx)
                        })),
                )
                .child(
                    tool_button(
                        ("closer-remove", ix),
                        tr(bardo, Text::TouchesCloserRemove),
                        true,
                        false,
                    )
                    .h(px(24.))
                    .min_w(px(24.))
                    .px_1()
                    .tipped()
                    .child(icon(IconName::Close, TEXT_2).size_3())
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            let closer = false;
                            this.edit(EditAction::SetCloser { line, closer }, cx);
                        },
                    )),
                )
        });
        block
            .child(grouped(Ways::Both, v_flex().gap_1().children(rows)))
            .when(none, |block| {
                block.child(hint(tr(bardo, Text::TouchesCloserEmpty)))
            })
            .child(
                h_flex().child(
                    tool_button(
                        "closer-add",
                        tr(bardo, Text::TouchesCloserAdd),
                        here.is_some(),
                        false,
                    )
                    .border_1()
                    .border_color(color(OUTLINE))
                    .child(tr(bardo, Text::TouchesCloserAdd))
                    .when_some(here, |button, line| {
                        button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.edit(EditAction::SetCloser { line, closer: true }, cx);
                        }))
                    }),
                ),
            )
    }

    /// A list of words, to be changed: of fillers in `language`, or of the
    /// words to cover.
    fn touches_list(
        &self,
        list: &WordField,
        language: Option<ContentLanguage>,
        cx: &Context<Self>,
    ) -> Div {
        let bardo = self.bardo.read(cx);
        let name: SharedString = match language {
            Some(language) => bardo
                .text_with(
                    Text::TouchesFillersList,
                    &[("language", &bardo.text(Text::ContentLanguageName(language)))],
                )
                .into(),
            None => tr(bardo, Text::TouchesMasksList),
        };
        v_flex()
            .gap_1()
            .pt_1()
            .child(label(name.clone(), TEXT_2).whitespace_normal())
            .child(field(name.clone(), &list.input))
            .when(list.is_empty(), |block| {
                block.child(hint(tr(
                    bardo,
                    match language {
                        Some(_) => Text::TouchesFillersEmpty,
                        None => Text::TouchesMasksEmpty,
                    },
                )))
            })
            .child(hint(tr(bardo, Text::TouchesListHint)))
            .when(language.is_some() && list.changed, |block| {
                block.child(
                    h_flex().child(
                        tool_button(
                            "touches-restore",
                            tr(bardo, Text::TouchesListRestore),
                            true,
                            false,
                        )
                        .border_1()
                        .border_color(color(OUTLINE))
                        .child(tr(bardo, Text::TouchesListRestore))
                        .on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| this.restore_fillers(cx)),
                        ),
                    ),
                )
            })
    }
}

/// A field in the editor's dark look, which keeps the focus a click gives it.
fn field(name: SharedString, input: &Entity<InputState>) -> Div {
    div()
        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
            cx.stop_propagation()
        })
        .child(kit::reached(
            Input::new(input)
                .aria_label(name)
                .small()
                .bg(color(APP))
                .text_color(color(TEXT))
                .border_color(color(OUTLINE)),
            input,
        ))
}

fn section(title: SharedString) -> Div {
    v_flex().gap_3().child(
        div()
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(color(TEXT))
            .child(title),
    )
}

fn hint(text: SharedString) -> Div {
    div()
        .text_size(px(11.))
        .text_color(color(TEXT_3))
        .child(text)
}
