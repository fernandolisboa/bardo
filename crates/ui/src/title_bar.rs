//! The window's title bar (issue #104), drawn by Bardo in the interface
//! theme in place of the native caption: Bardo's mark and name, the
//! project switcher (issue #333), a drag area, *Search or go to…* (issue
//! #407) with the Appearance button (issue #404) right of it in the
//! bar's centre, a second drag area, the jobs line (issue #398) and the
//! minimize / maximize / close buttons.
//!
//! On Windows every part declares what it is ([`WindowControlArea`]) and
//! the system does the rest, as it does for its own caption: dragging,
//! double click to maximize, snapping and the snap layouts flyout on the
//! maximize button. The window's menu is the exception: Windows leaves it
//! out over a bar it did not draw, so a right click opens it from here
//! ([`crate::window_menu`]). Elsewhere the bar drags and
//! zooms the window itself, and leaves the buttons to the window manager
//! when it draws its own decorations.

use bardo_app::{Bardo, Text};
#[cfg(not(target_os = "windows"))]
use gpui_kit::component::InteractiveElementExt as _;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{Icon, IconName, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Decorations, Hsla, MouseButton, Pixels, SharedString, Window,
    WindowControlArea, div,
};

use crate::appearance::{EditorColor, editor_color, look};
use crate::brand::{Ink, Lockup};
use crate::kit::{self, As, Spoken as _, TextRoles as _};
use crate::shell::tr;

/// Height of the bar, in px at 100% interface size.
const HEIGHT: f32 = 32.;
/// Side of the mark: the small mark's size, as the window icon's 20 px.
const MARK: f32 = 20.;
/// Width of each window button, as Windows draws its own.
const BUTTON_WIDTH: f32 = 46.;
/// The narrowest the drag area between the switcher and the jobs line
/// gets, at every window width: the window can always be moved, and
/// Windows keeps its caption menu and snapping there.
const DRAG_MIN_WIDTH: f32 = 120.;

/// The bar's height on screen: what a layer over the window leaves clear.
pub(crate) fn height() -> Pixels {
    kit::scaled_px(HEIGHT)
}

/// What the bar is painted with.
#[derive(Debug, Clone, Copy)]
pub struct Colors {
    pub background: Hsla,
    pub border: Hsla,
    pub border_width: Pixels,
    pub text: Hsla,
    /// The quieter ink: the jobs line while nothing runs.
    pub text2: Hsla,
    pub mark: Ink,
    pub hover: Hsla,
    /// The ring of what has the keyboard.
    pub ring: Hsla,
    pub close: Hsla,
    pub on_close: Hsla,
}

impl Colors {
    /// The interface theme's colors, over the screens.
    pub fn interface(cx: &App) -> Self {
        let t = look(cx).tokens;
        Self {
            background: t.surface,
            border: t.border,
            border_width: t.border_width,
            text: t.text,
            text2: t.text2,
            mark: Ink::interface(look(cx).theme, t.accent_text),
            hover: t.hover,
            ring: t.focus,
            close: t.danger,
            on_close: t.surface,
        }
    }

    /// The editor's palette, over the editor.
    pub fn editor(cx: &App) -> Self {
        Self {
            background: editor_color(EditorColor::Panel),
            border: editor_color(EditorColor::Hairline),
            border_width: kit::fixed(1.),
            text: editor_color(EditorColor::Text),
            text2: editor_color(EditorColor::Text2),
            // Where the editor tints the mark it wears the theme's own palette,
            // whose accent for text reads on its ground.
            mark: Ink::editor(look(cx).theme, look(cx).tokens.accent_text),
            hover: editor_color(EditorColor::RaisedHover),
            ring: editor_color(EditorColor::Text),
            close: editor_color(EditorColor::Error),
            on_close: editor_color(EditorColor::App),
        }
    }
}

/// The bar, with Bardo's mark and wordmark.
#[derive(IntoElement)]
pub struct TitleBar {
    colors: Colors,
    /// The chip after the name on a copy built from source.
    dev: Option<SharedString>,
    /// The project switcher, after the mark; outside the drag area, so it
    /// takes clicks.
    switcher: Option<AnyElement>,
    /// *Search or go to…* (#407), in the bar's centre; outside the drag
    /// areas, so it takes clicks.
    search: Option<AnyElement>,
    /// The Appearance button (#404), right of the search; outside the
    /// drag areas, so it takes clicks.
    appearance: Option<AnyElement>,
    /// The jobs line, before the window's buttons.
    jobs: Option<JobsLine>,
    /// What the window's own buttons are called.
    names: ButtonNames,
}

/// The names of the window's buttons, by [`Button`].
type ButtonNames = [SharedString; 4];

/// The jobs line (CONTEXT.md, "Jobs line"): what is running, in a few
/// words, at the right of the bar. A click opens or closes the jobs
/// panel, as the navigation's Jobs entry does.
pub struct JobsLine {
    /// "2 jobs in progress".
    pub line: SharedString,
    /// What it opens, for its tooltip: "Jobs".
    pub name: SharedString,
    /// Whether any job is queued or running.
    pub working: bool,
    /// Whether the jobs panel is open.
    pub open: bool,
    pub on_click: crate::parts::OnClick,
}

impl TitleBar {
    pub fn new(bardo: &Bardo, colors: Colors) -> Self {
        Self {
            colors,
            names: Button::ALL.map(|button| tr(bardo, button.name())),
            dev: None,
            switcher: None,
            search: None,
            appearance: None,
            jobs: None,
        }
    }

    pub fn dev(mut self, label: Option<SharedString>) -> Self {
        self.dev = label;
        self
    }

    pub fn switcher(mut self, switcher: Option<AnyElement>) -> Self {
        self.switcher = switcher;
        self
    }

    /// *Search or go to…*, on every screen and over the editor.
    pub fn search(mut self, search: AnyElement) -> Self {
        self.search = Some(search);
        self
    }

    /// The Appearance button, on every screen and over the editor.
    pub fn appearance(mut self, appearance: AnyElement) -> Self {
        self.appearance = Some(appearance);
        self
    }

    /// The jobs line; `None` in a window too narrow for it, where the
    /// navigation's Jobs entry says the same.
    pub fn jobs(mut self, jobs: Option<JobsLine>) -> Self {
        self.jobs = jobs;
        self
    }
}

/// Whether a press on the drag area may still turn into a window move or, on
/// Windows, into the window's menu.
struct Pressed(bool);

impl RenderOnce for TitleBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = self.colors;
        let brand = h_flex()
            .pl_3()
            // Room for the traffic lights, which macOS keeps drawing.
            .when(cfg!(target_os = "macos"), |brand| brand.pl(kit::fixed(80.)))
            .items_center()
            .gap_2()
            .child(Lockup::new(kit::scaled_px(MARK), colors.mark, colors.text))
            .children(self.dev.map(|label| {
                div()
                    .px(kit::scaled(6.))
                    .rounded(kit::fixed(4.))
                    .border_1()
                    .border_color(colors.border)
                    .text_caption()
                    .font_semibold()
                    .child(label)
            }));
        let drag = drag_area("title-bar-drag", window, cx)
            .flex_none()
            .child(brand);
        // The switcher gives way before the drag area does: its name
        // ends in "…" in a window too narrow for it.
        let switcher = self.switcher.map(|switcher| {
            h_flex()
                .flex_shrink(1.)
                .min_w_0()
                .overflow_hidden()
                .h_full()
                .items_center()
                .gap_2()
                .pl_2()
                .child(
                    div()
                        .flex_none()
                        .text_body()
                        .text_color(colors.border)
                        .child("/"),
                )
                .child(switcher)
        });
        let rest = drag_area("title-bar-drag-rest", window, cx)
            .flex_1()
            .flex_shrink_0()
            .min_w(kit::scaled(DRAG_MIN_WIDTH));
        // The second drag area holds the search and the Appearance
        // button in the bar's centre; it is the first to give way.
        let after = drag_area("title-bar-drag-after", window, cx)
            .flex_1()
            .min_w_0();
        let jobs = self.jobs.map(|jobs| jobs_line(jobs, colors));
        // The field narrows itself before the drag area does: it sits in
        // the bar's own row, with the width and the floor it brings.
        let search = self.search;
        let appearance = self.appearance.map(|button| {
            h_flex()
                .flex_none()
                .h_full()
                .items_center()
                .px_1()
                .child(button)
        });
        h_flex()
            .id("title-bar")
            .flex_none()
            .w_full()
            .h(kit::scaled(HEIGHT))
            // Some styles' buttons are taller than the bar: the ring of one
            // closes inside it.
            .overflow_hidden()
            .bg(colors.background)
            .border_b(colors.border_width)
            .border_color(colors.border)
            .text_color(colors.text)
            .child(drag)
            .children(switcher)
            .child(rest)
            .children(search)
            .children(appearance)
            .child(after)
            .children(jobs)
            .when(draws_buttons(window), |bar| {
                bar.child(buttons(&self.names, colors, window))
            })
    }
}

/// The jobs line: an icon and the line, in the quieter ink while nothing
/// runs. Outside the drag area, so it takes clicks.
fn jobs_line(jobs: JobsLine, colors: Colors) -> AnyElement {
    let JobsLine {
        line,
        name,
        working,
        open,
        on_click,
    } = jobs;
    let icon = if working {
        Icon::new(IconName::LoaderCircle)
    } else {
        Icon::new(crate::icons::destination(bardo_app::Destination::Jobs))
    };
    // Its name is on it: the tooltip alone says what it opens.
    kit::press_on(h_flex(), "title-bar-jobs", line.clone())
        .ringed(colors.ring, kit::fixed(4.))
        .flex_none()
        .h_full()
        .px_3()
        .gap(kit::scaled(6.))
        .items_center()
        .cursor_pointer()
        .text_caption()
        .whitespace_nowrap()
        .text_color(if working { colors.text } else { colors.text2 })
        .when(open, |jobs| jobs.bg(colors.hover).text_color(colors.text))
        .hover(move |jobs| jobs.bg(colors.hover).text_color(colors.text))
        .child(icon.size(kit::scaled(14.)).flex_none())
        .child(line)
        .tooltip(kit::tip(name))
        .on_click(move |event, window, cx| on_click(event, window, cx))
        .into_any_element()
}

/// A part of the bar that moves the window, as the system's caption does.
fn drag_area(
    id: &'static str,
    window: &mut Window,
    cx: &mut App,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let drag = h_flex().id(id).h_full().min_w_0().items_center();
    #[cfg(target_os = "windows")]
    {
        // The press stays here too: handed on, Windows may wait for the
        // release itself, and the bar would never hear of it.
        let pressed = window.use_keyed_state(id, cx, |_, _| Pressed(false));
        let down = pressed.clone();
        let out = pressed.clone();
        drag.window_control_area(WindowControlArea::Drag)
            .on_mouse_down(MouseButton::Right, move |_, _, cx| {
                cx.stop_propagation();
                down.update(cx, |pressed, _| pressed.0 = true);
            })
            .on_mouse_down_out(move |_, _, cx| {
                out.update(cx, |pressed, _| pressed.0 = false);
            })
            .on_mouse_up(MouseButton::Right, move |_, _, cx| {
                if pressed.update(cx, |pressed, _| std::mem::take(&mut pressed.0)) {
                    cx.stop_propagation();
                    crate::window_menu::open(cx);
                }
            })
    }
    #[cfg(not(target_os = "windows"))]
    {
        // Without the system's caption the bar moves the window itself,
        // once the pointer moves, so a double click still reaches it.
        let pressed = window.use_keyed_state(id, cx, |_, _| Pressed(false));
        let down = pressed.clone();
        let up = pressed.clone();
        let out = pressed.clone();
        drag.on_mouse_down(MouseButton::Left, move |_, _, cx| {
            down.update(cx, |pressed, _| pressed.0 = true);
        })
        .on_mouse_up(MouseButton::Left, move |_, _, cx| {
            up.update(cx, |pressed, _| pressed.0 = false);
        })
        .on_mouse_down_out(move |_, _, cx| {
            out.update(cx, |pressed, _| pressed.0 = false);
        })
        .on_mouse_move(move |_, window, cx| {
            if pressed.update(cx, |pressed, _| std::mem::take(&mut pressed.0)) {
                window.start_window_move();
            }
        })
        .on_double_click(|_, window, _| window.zoom_window())
        .on_mouse_down(MouseButton::Right, |event, window, _| {
            window.show_window_menu(event.position);
        })
    }
}

/// Whether the window's buttons are Bardo's to draw: always on Windows,
/// on Linux only when the window manager leaves decorations to the app.
fn draws_buttons(window: &Window) -> bool {
    if cfg!(target_os = "macos") {
        return false;
    }
    !cfg!(target_os = "linux") || matches!(window.window_decorations(), Decorations::Client { .. })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Button {
    Minimize,
    Maximize,
    Restore,
    Close,
}

impl Button {
    const ALL: [Button; 4] = [
        Button::Minimize,
        Button::Maximize,
        Button::Restore,
        Button::Close,
    ];

    fn id(self) -> &'static str {
        match self {
            Button::Minimize => "window-minimize",
            Button::Maximize => "window-maximize",
            Button::Restore => "window-restore",
            Button::Close => "window-close",
        }
    }

    fn icon(self) -> IconName {
        match self {
            Button::Minimize => IconName::WindowMinimize,
            Button::Maximize => IconName::WindowMaximize,
            Button::Restore => IconName::WindowRestore,
            Button::Close => IconName::WindowClose,
        }
    }

    fn name(self) -> Text {
        match self {
            Button::Minimize => Text::WindowMinimize,
            Button::Maximize => Text::WindowMaximize,
            Button::Restore => Text::WindowRestore,
            Button::Close => Text::WindowClose,
        }
    }

    fn area(self) -> WindowControlArea {
        match self {
            Button::Minimize => WindowControlArea::Min,
            Button::Maximize | Button::Restore => WindowControlArea::Max,
            Button::Close => WindowControlArea::Close,
        }
    }
}

fn buttons(names: &ButtonNames, colors: Colors, window: &Window) -> AnyElement {
    let supported = window.window_controls();
    let size = if window.is_maximized() {
        Button::Restore
    } else {
        Button::Maximize
    };
    h_flex()
        .h_full()
        .flex_none()
        .when(supported.minimize, |row| {
            row.child(button(Button::Minimize, names, colors))
        })
        .when(supported.maximize, |row| {
            row.child(button(size, names, colors))
        })
        .child(button(Button::Close, names, colors))
        .into_any_element()
}

fn button(which: Button, names: &ButtonNames, colors: Colors) -> AnyElement {
    let name = names[which as usize].clone();
    let (hover, ink) = if which == Button::Close {
        (colors.close, colors.on_close)
    } else {
        (colors.hover, colors.text)
    };
    div()
        .id(which.id())
        .flex()
        .flex_none()
        .w(kit::scaled(BUTTON_WIDTH))
        .h_full()
        .items_center()
        .justify_center()
        .hover(move |style| style.bg(hover).text_color(ink))
        .child(Icon::new(which.icon()).size(kit::scaled(14.)))
        .spoken(As::Button, name.clone())
        // Windows presses the button itself, from the area it reports.
        .when(cfg!(target_os = "windows"), |button| {
            button.window_control_area(which.area())
        })
        .when(!cfg!(target_os = "windows"), |button| {
            button
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_press(As::Button, name, move |_, window, _| match which {
                    Button::Minimize => window.minimize_window(),
                    Button::Maximize | Button::Restore => window.zoom_window(),
                    Button::Close => window.remove_window(),
                })
        })
        .into_any_element()
}
