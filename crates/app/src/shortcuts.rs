//! The keyboard shortcuts the Guide lists, by where they work. Key names
//! are the keyboard's own and read the same in every language.

use crate::Text;

/// One shortcut: the keys (any of them works) and what they do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    pub keys: &'static [&'static str],
    pub action: Text,
}

/// Shortcuts that work in the same place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortcutGroup {
    pub name: Text,
    pub shortcuts: &'static [Shortcut],
}

const fn shortcut(keys: &'static [&'static str], action: &'static str) -> Shortcut {
    Shortcut {
        keys,
        action: Text::ShortcutAction(action),
    }
}

/// Every shortcut the app has, in the order the Guide lists them.
pub const SHORTCUTS: &[ShortcutGroup] = &[
    ShortcutGroup {
        name: Text::ShortcutGroup("search"),
        shortcuts: &[
            shortcut(&["Ctrl+K"], "search_open"),
            shortcut(&["↑", "↓"], "search_move"),
            shortcut(&["Enter"], "search_run"),
            shortcut(&["Esc"], "search_close"),
        ],
    },
    ShortcutGroup {
        name: Text::ShortcutGroup("navigation"),
        shortcuts: &[
            shortcut(&["Tab", "Shift+Tab"], "nav_enter"),
            shortcut(&["↑", "↓"], "nav_places"),
            shortcut(&["←", "→"], "nav_stages"),
            shortcut(&["Home", "End"], "nav_ends"),
            shortcut(&["Enter", "Space"], "nav_open"),
        ],
    },
    ShortcutGroup {
        name: Text::ShortcutGroup("guide"),
        shortcuts: &[
            shortcut(&["F1"], "guide_open"),
            shortcut(&["Shift+F1"], "tour_screen"),
            shortcut(&["Ctrl+F1"], "ask_open"),
            shortcut(&["↑", "↓"], "guide_move"),
            shortcut(&["Enter"], "guide_pick"),
            shortcut(&["Ctrl+Enter"], "ask_send"),
            shortcut(&["Esc"], "guide_clear"),
        ],
    },
    ShortcutGroup {
        name: Text::ShortcutGroup("tour"),
        shortcuts: &[
            shortcut(&["→", "Enter"], "tour_next"),
            shortcut(&["←"], "tour_back"),
            shortcut(&["↑", "↓"], "tour_scroll"),
            shortcut(&["Esc"], "tour_close"),
            shortcut(&["Tab", "Shift+Tab"], "tour_buttons"),
        ],
    },
    ShortcutGroup {
        name: Text::ShortcutGroup("lists"),
        shortcuts: &[
            shortcut(&["Tab", "Shift+Tab"], "list_enter"),
            shortcut(&["↑", "↓"], "list_move"),
            shortcut(&["←", "→"], "list_across"),
            shortcut(&["Home", "End"], "list_ends"),
            shortcut(&["Space"], "list_tick"),
            shortcut(&["Enter"], "list_accept"),
        ],
    },
    ShortcutGroup {
        name: Text::ShortcutGroup("editor"),
        shortcuts: &[
            shortcut(&["Space"], "play"),
            shortcut(&["←", "→"], "frame"),
            shortcut(&["Home", "End"], "start_end"),
            shortcut(&["S"], "split"),
            shortcut(&["T"], "transition"),
            shortcut(&["[", "]"], "trim"),
            shortcut(&["Delete"], "delete"),
            shortcut(&["Alt+←", "Alt+→"], "nudge"),
            shortcut(&["Ctrl+←", "Ctrl+→"], "select_beside"),
            shortcut(&["↑", "↓"], "select_across"),
            shortcut(&["Esc"], "deselect"),
            shortcut(&["Ctrl+Z"], "undo"),
            shortcut(&["Ctrl+Y", "Ctrl+Shift+Z"], "redo"),
            shortcut(&["Tab", "Shift+Tab"], "editor_controls"),
            shortcut(&["Enter", "Space"], "editor_press"),
            shortcut(&["F1"], "editor_guide"),
            shortcut(&["Shift+F1"], "editor_tour"),
        ],
    },
    ShortcutGroup {
        name: Text::ShortcutGroup("footage"),
        shortcuts: &[
            shortcut(&["Space"], "footage_play"),
            shortcut(&["←", "→"], "footage_seek"),
            shortcut(&["I"], "footage_start"),
            shortcut(&["O"], "footage_end"),
            shortcut(&["Esc"], "footage_close"),
        ],
    },
    ShortcutGroup {
        name: Text::ShortcutGroup("suggestions"),
        shortcuts: &[
            shortcut(&["N"], "next_cut"),
            shortcut(&["A"], "accept_cut"),
            shortcut(&["R"], "reject_cut"),
        ],
    },
];
