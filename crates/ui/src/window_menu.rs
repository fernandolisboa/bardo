//! The window's own menu (Restore, Move, Size, Minimize, Maximize, Close) at
//! the pointer, for a right click on the title bar (issue #1083).
//!
//! Windows opens it by itself only over a caption it draws. Over Bardo's it
//! has to be asked, and a choice made there comes back to the caller instead
//! of reaching the window, so it is passed on as the command Windows sends.

use gpui_kit::App;
use winsafe::{GetCursorPos, HMENU, HWND, IdPos, MENUITEMINFO, POINT, SysResult, co};

/// Opens the menu of the window in use at the pointer.
pub(crate) fn open(cx: &App) {
    // The press that led here made it the active one.
    let Some(window) = HWND::GetActiveWindow() else {
        return;
    };
    let at = match GetCursorPos() {
        Ok(at) => at,
        Err(error) => return tracing::warn!(%error, "no pointer to open the window's menu at"),
    };
    // Both calls below last as long as the menu, or the move, does, and the
    // window draws meanwhile: GPUI must not be in the middle of an event.
    cx.spawn(async move |_| {
        match choose(&window, at) {
            Ok(Some(command)) => {
                windows_win::raw::window::send_sys_command(window.ptr(), command, 0);
            }
            Ok(None) => {}
            // A menu closed without a choice may come back as this too, with
            // whatever error the thread met last.
            Err(error) => tracing::debug!(%error, "nothing chosen in the window's menu"),
        }
    })
    .detach();
}

/// Shows the menu and waits for a choice; `None` when it was closed without
/// one.
fn choose(window: &HWND, at: POINT) -> SysResult<Option<usize>> {
    let Some(menu) = window.GetSystemMenu(false) else {
        return Ok(None);
    };
    offer(&menu, window.IsZoomed());
    let flags = co::TPM::RETURNCMD | co::TPM::RIGHTBUTTON;
    let chosen = menu.TrackPopupMenu(flags, at, window)?;
    Ok(chosen.and_then(|command| usize::try_from(command).ok()))
}

/// Grays what the window cannot do now, as Windows does when it opens the
/// menu itself. An entry it refuses stays as it was: the menu still opens.
fn offer(menu: &HMENU, maximized: bool) {
    for (command, offered) in [
        (co::SC::RESTORE, maximized),
        (co::SC::MOVE, !maximized),
        (co::SC::SIZE, !maximized),
        (co::SC::MAXIMIZE, !maximized),
    ] {
        let mut state = MENUITEMINFO::default();
        state.fMask = co::MIIM::STATE;
        state.fState = if offered {
            co::MFS::ENABLED
        } else {
            co::MFS::GRAYED
        };
        let _ = menu.SetMenuItemInfo(IdPos::Id(command.raw() as u16), &state);
    }
}
