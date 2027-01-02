//! The Appearance button of the title bar and the panel it opens (issue
//! #404): the choices tried often (interface style, mode, the theme of
//! the mode showing, accent, density), each applied at once while the
//! panel stays open, and the way to the rest in Settings › Appearance.
//! The choices themselves are `appearance_choices`' — the same pieces
//! Settings draws — so the two never differ in what a choice does.

use std::rc::Rc;

use bardo_app::bardo_domain::{
    Accent, Density, ModeChoice, ThemeMode, UiLanguage, UiStyle, UiTheme,
};
use bardo_app::{Bardo, Control, Text, TourAnchor};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::{Icon, IconName, IndexPath, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Context, DispatchPhase, Entity, EventEmitter,
    HitboxBehavior, MouseDownEvent, Point, SharedString, Subscription, Window, canvas, div,
};

use crate::appearance::{self, look};
use crate::appearance_choices::{self, CardFor, OnPick, ThemeSelect};
use crate::icons::Lucide;
use crate::kit::{self, TextRoles as _};
use crate::shell::tr;

/// The panel's width, in px at 100%.
const WIDTH: f32 = 436.;
/// The column the rows' labels take, in px at 100%.
const LABELS: f32 = 84.;

/// The panel's last line was clicked: Settings › Appearance.
pub struct OpenAppearanceSettings;

/// The Appearance button and its panel.
pub struct AppearanceButton {
    bardo: Entity<Bardo>,
    open: bool,
    /// The themes of the mode showing.
    themes: ThemeSelect,
    /// The editor is what the window shows: the panel says it keeps its
    /// own look.
    over_editor: bool,
    /// What the select was last filled for: nothing is refilled, and an
    /// open list keeps its place, while none of them moved.
    themes_for: Option<(UiLanguage, ThemeMode, UiTheme)>,
    /// The last choice could not be saved.
    problem: Option<Text>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<OpenAppearanceSettings> for AppearanceButton {}

impl AppearanceButton {
    pub fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mode = Self::mode_showing(&bardo, window, cx);
        let themes = {
            let choices = appearance_choices::theme_choices(bardo.read(cx), mode);
            let at = Self::theme_at(&bardo, mode, cx);
            cx.new(|cx| SelectState::new(choices, at.map(IndexPath::new), window, cx))
        };
        let subscriptions = vec![
            cx.subscribe_in(
                &themes,
                window,
                |this, _, event: &SelectEvent<_>, window, cx| {
                    let SelectEvent::Confirm(Some(theme)) = event else {
                        return;
                    };
                    let saved =
                        appearance_choices::set_theme_of_mode(&this.bardo, *theme, window, cx);
                    this.said(saved, cx);
                },
            ),
            // A choice made elsewhere (Settings, an import) shows here too.
            cx.observe_in(&bardo, window, |this, _, window, cx| {
                this.refresh_themes(window, cx);
                cx.notify();
            }),
            // Under the mode *Windows*, the themes offered are those of
            // the mode Windows is in.
            cx.observe_window_appearance(window, |this, window, cx| {
                this.refresh_themes(window, cx);
                cx.notify();
            }),
        ];
        Self {
            bardo,
            open: false,
            themes,
            over_editor: false,
            themes_for: None,
            problem: None,
            _subscriptions: subscriptions,
        }
    }

    /// Whether the editor is what the window shows.
    pub fn set_over_editor(&mut self, over: bool, cx: &mut Context<Self>) {
        if self.over_editor != over {
            self.over_editor = over;
            cx.notify();
        }
    }

    /// Opens the panel, as the button does: the command palette's
    /// *Appearance…* (#407). The panel takes the keyboard.
    pub fn open_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_open(true, window, cx);
    }

    /// Closes the panel: *Search or go to…* opens over it.
    pub fn put_away(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_open(false, window, cx);
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens or closes the panel, as the button does: for the showcase
    /// walk.
    #[cfg(any(test, feature = "showcase"))]
    pub fn show(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.set_open(open, window, cx);
    }

    /// The mode on screen: the chosen one, or Windows' under *Windows*.
    fn mode_showing(bardo: &Entity<Bardo>, window: &Window, cx: &gpui_kit::App) -> ThemeMode {
        bardo
            .read(cx)
            .ui_theme()
            .showing(appearance::system_mode(window))
    }

    /// Where `mode`'s theme is among the themes of that mode.
    fn theme_at(bardo: &Entity<Bardo>, mode: ThemeMode, cx: &gpui_kit::App) -> Option<usize> {
        let chosen = bardo.read(cx).ui_theme().of_mode(mode);
        UiTheme::of_mode(mode).position(|theme| theme == chosen)
    }

    /// The select follows the mode showing and the theme chosen for it.
    fn refresh_themes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mode = Self::mode_showing(&self.bardo, window, cx);
        let chosen = self.bardo.read(cx).ui_theme().of_mode(mode);
        let now = Some((self.bardo.read(cx).ui_language(), mode, chosen));
        if self.themes_for == now {
            return;
        }
        self.themes_for = now;
        let choices = appearance_choices::theme_choices(self.bardo.read(cx), mode);
        self.themes.update(cx, |select, cx| {
            select.set_items(choices, window, cx);
            select.set_selected_value(&chosen, window, cx);
        });
    }

    fn set_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.open == open {
            return;
        }
        self.open = open;
        self.problem = None;
        if open {
            self.refresh_themes(window, cx);
        }
        cx.notify();
    }

    /// Says whether a choice was saved.
    fn said(&mut self, saved: Result<(), Text>, cx: &mut Context<Self>) {
        self.problem = saved.err();
        cx.notify();
    }

    /// The button: a half-filled circle, the word and a chevron; the
    /// icon alone in a window too narrow for the word.
    fn trigger(&self, narrow: bool, cx: &gpui_kit::App) -> crate::kit::Button {
        let name = tr(self.bardo.read(cx), Text::AppearanceButton);
        // Over the editor the title bar wears the editor's palette.
        let ink = if self.over_editor {
            crate::title_bar::Colors::editor(cx).text
        } else {
            look(cx).tokens.text
        };
        kit::button_holding("appearance-button", name.clone(), kit::Rank::Quiet).child(
            h_flex()
                .gap(kit::scaled(6.))
                .items_center()
                .text_color(ink)
                .child(Icon::new(Lucide::Contrast).size(kit::scaled(14.)))
                .when(!narrow, |row| {
                    row.child(div().text_body().child(name))
                        .child(Icon::new(IconName::ChevronDown).size(kit::scaled(12.)))
                }),
        )
    }

    /// One row of the panel: its label in the labels' column, then the
    /// control.
    fn row(label: SharedString, control: impl IntoElement, cx: &gpui_kit::App) -> gpui_kit::Div {
        h_flex()
            .gap_2()
            .items_start()
            .child(
                div()
                    .flex_none()
                    .w(kit::scaled(LABELS))
                    .pt(kit::scaled(5.))
                    .text_caption()
                    .text_color(look(cx).tokens.text2)
                    .child(label.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(kit::with_label(label, control)),
            )
    }

    fn render_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = look(cx).tokens;
        let this = cx.entity().downgrade();
        // What each group runs: save, show, and say when it failed.
        fn pick<T: 'static>(
            this: &gpui_kit::WeakEntity<AppearanceButton>,
            save: impl Fn(&Entity<Bardo>, T, &mut Window, &mut gpui_kit::App) -> Result<(), Text>
            + 'static,
        ) -> OnPick<T> {
            let this = this.clone();
            Rc::new(move |value, window, cx| {
                let Some(panel) = this.upgrade() else { return };
                let bardo = panel.read(cx).bardo.clone();
                let saved = save(&bardo, value, window, cx);
                panel.update(cx, |panel, cx| panel.said(saved, cx));
            })
        }
        let on_style: OnPick<UiStyle> = pick(&this, |bardo, style, _, cx| {
            appearance_choices::set_style(bardo, style, cx)
        });
        let on_mode: OnPick<ModeChoice> = pick(&this, |bardo, mode, window, cx| {
            appearance_choices::set_mode(bardo, mode, window, cx)
        });
        let on_accent: OnPick<Accent> = pick(&this, |bardo, accent, window, cx| {
            appearance_choices::set_accent(bardo, accent, window, cx)
        });
        let on_density: OnPick<Density> = pick(&this, |bardo, density, window, cx| {
            appearance_choices::set_density(bardo, density, window, cx)
        });

        let styles =
            appearance_choices::style_cards(&self.bardo, CardFor::Panel, on_style, window, cx);
        let accent = appearance_choices::accent_control(
            &self.bardo,
            "appearance-panel-accent",
            on_accent,
            window,
            cx,
        );
        let bardo = self.bardo.read(cx);
        let caption = |text: Text| {
            div()
                .text_caption()
                .text_color(t.text2)
                .child(tr(bardo, text))
        };
        let (mode, density) = (bardo.ui_theme().mode, bardo.ui_density());
        let modes = kit::segmented(
            "appearance-panel-mode",
            ModeChoice::ALL.map(|mode| tr(bardo, Text::ModeChoiceName(mode))),
            ModeChoice::ALL
                .into_iter()
                .position(|choice| choice == mode),
            move |picked: &usize, window, cx| {
                if let Some(mode) = ModeChoice::ALL.get(*picked) {
                    on_mode(*mode, window, cx);
                }
            },
            cx,
        );
        let densities = kit::segmented(
            "appearance-panel-density",
            Density::ALL.map(|choice| tr(bardo, Text::DensityName(choice))),
            Density::ALL
                .into_iter()
                .position(|choice| choice == density),
            move |picked: &usize, window, cx| {
                if let Some(density) = Density::ALL.get(*picked) {
                    on_density(*density, window, cx);
                }
            },
            cx,
        );
        let all = tr(bardo, Text::AppearancePanelAll);
        let theme_label = tr(bardo, Text::AppearanceTheme);
        let panel = v_flex()
            .key_context(kit::IN_POPOVER)
            .w(kit::scaled(WIDTH))
            .gap_3()
            .when(self.over_editor, |panel| {
                panel.child(kit::field_note(tr(bardo, Text::AppearanceEditorKeeps), cx))
            })
            .child(
                v_flex()
                    .gap_2()
                    .child(caption(Text::AppearanceStyle))
                    .child(styles),
            )
            .child(Self::row(tr(bardo, Text::AppearanceMode), modes, cx))
            .child(Self::row(
                theme_label,
                kit::select(&self.themes).w_full(),
                cx,
            ))
            .child(Self::row(tr(bardo, Text::AppearanceAccent), accent, cx))
            .child(Self::row(tr(bardo, Text::AppearanceDensity), densities, cx))
            .children(
                self.problem
                    .map(|problem| kit::field_refusal(problem, bardo, cx)),
            )
            .child(
                div()
                    .pt_2()
                    .border_t(t.border_width)
                    .border_color(t.border)
                    .child(kit::link("appearance-panel-all", all).on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| {
                            this.set_open(false, window, cx);
                            cx.emit(OpenAppearanceSettings);
                        },
                    ))),
            );
        // The popover's own padding, here so that the edge is the panel's.
        div()
            .debug_selector(|| "appearance-panel".into())
            .relative()
            .p_3()
            .child(panel)
            .child(pressed_outside(cx.listener(|this, _: &(), window, cx| {
                this.set_open(false, window, cx);
            })))
            .into_any_element()
    }
}

/// Runs `leave` at a press outside the panel it fills. The list of themes
/// reaches past the panel's edge: a press there is a choice, and the
/// popover's own way to close would take the list away before it is made.
fn pressed_outside(leave: impl Fn(&(), &mut Window, &mut App) + 'static) -> impl IntoElement {
    canvas(
        |panel, window, _| {
            let all = Bounds::new(Point::default(), window.viewport_size());
            (panel, window.insert_hitbox(all, HitboxBehavior::Normal))
        },
        move |_, (panel, all), window, _| {
            window.on_mouse_event(move |press: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture
                    && !panel.contains(&press.position)
                    // Nothing in the way: an open list is.
                    && all.is_hovered_at(press.position, window)
                {
                    leave(&(), window, cx);
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

impl Render for AppearanceButton {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Under 960 px of window the button shows its icon only.
        let narrow = !crate::layout::window_class(cx).navigation_whole();
        let trigger = self.trigger(narrow, cx);
        let name = tr(self.bardo.read(cx), Text::AppearanceButton);
        let this = cx.entity();
        let on_change = cx.entity().downgrade();
        let popover = Popover::new("appearance-panel")
            .open(self.open)
            .overlay_closable(false)
            .p_0()
            .on_open_change(move |open, window, cx| {
                let open = *open;
                let _ = on_change.update(cx, |this, cx| this.set_open(open, window, cx));
            })
            .trigger(trigger)
            .content(move |_, window, cx| {
                this.update(cx, |this, cx| this.render_panel(window, cx))
            });
        kit::anchor(
            TourAnchor::Control(Control::AppearanceButton),
            div()
                .id("appearance-button-tip")
                .flex_none()
                .child(popover)
                .when(!self.open, |boxed| boxed.tooltip(kit::tip(name))),
        )
    }
}

#[cfg(test)]
mod tests {
    use bardo_app::bardo_domain::UiStyle;
    use gpui_kit::{Modifiers, TestAppContext, px, size};

    use super::*;
    use crate::headless;

    /// Under a theme with its own accent the panel is short, and the list
    /// of themes ends below it.
    #[gpui_kit::test]
    fn a_theme_listed_past_the_panels_edge_is_picked(cx: &mut TestAppContext) {
        let bardo = headless::bardo();
        cx.update(|cx| {
            gpui_kit::init(cx);
            appearance::init(UiStyle::Bancada, appearance::Choices::of(&bardo), cx);
        });
        let bardo = cx.new(|_| bardo);
        let (button, cx) = {
            let bardo = bardo.clone();
            cx.add_window_view(|window, cx| AppearanceButton::new(bardo, window, cx))
        };
        cx.simulate_resize(size(px(1260.), px(780.)));
        let mode = button.update_in(cx, |button, window, cx| {
            let mode = AppearanceButton::mode_showing(&button.bardo, window, cx);
            let themes: Vec<UiTheme> = UiTheme::of_mode(mode).collect();
            let [.., before, last] = themes[..] else {
                panic!("two themes at least");
            };
            appearance_choices::set_theme_of_mode(&button.bardo, before, window, cx).unwrap();
            button.open_panel(window, cx);
            (mode, last)
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        button.update_in(cx, |button, window, cx| {
            button
                .themes
                .update(cx, |themes, cx| themes.focus(window, cx));
        });
        cx.simulate_keystrokes("down");
        cx.run_until_parked();

        let panel = cx.debug_bounds("appearance-panel").expect("the panel");
        let past = gpui_kit::point(panel.center().x, panel.bottom() + px(8.));
        cx.simulate_click(past, Modifiers::none());
        cx.run_until_parked();
        let (mode, last) = mode;
        let chosen = bardo.read_with(cx, |bardo, _| bardo.ui_theme().of_mode(mode));
        assert_eq!(chosen, last);
        assert!(button.read_with(cx, |button, _| button.is_open()));

        cx.simulate_click(past, Modifiers::none());
        cx.run_until_parked();
        assert!(!button.read_with(cx, |button, _| button.is_open()));
    }
}
