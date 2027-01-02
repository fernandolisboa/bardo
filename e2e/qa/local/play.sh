#!/bin/sh
# A screen and a session of its own for play.py. See README.md beside it.
here=$(cd "$(dirname "$0")" && pwd)
screen=${BARDO_QA_SCREEN:-90}
# A screen that was killed leaves its lock behind: its process tells.
kill -0 "$(cat "/tmp/.X$screen-lock" 2>/dev/null)" 2>/dev/null || {
    rm -f "/tmp/.X$screen-lock" "/tmp/.X11-unix/X$screen"
    Xvfb ":$screen" -screen 0 1920x1080x24 >/dev/null 2>&1 & sleep 1
}
export DISPLAY=":$screen" NO_AT_BRIDGE=0 PYTHONUNBUFFERED=1
unset WAYLAND_DISPLAY
# Bardos on two screens otherwise find each other's controls.
export XDG_RUNTIME_DIR="/tmp/bardo-qa-run-$screen"
mkdir -p -m 700 "$XDG_RUNTIME_DIR"
# A key for each letter of Portuguese: xdotool lends one to a letter that has none, and takes it back before Bardo reads it.
xkbcomp -w 0 - "$DISPLAY" 2>/dev/null <<'END'
xkb_keymap {
xkb_keycodes { include "evdev+aliases(qwerty)" };
xkb_types { include "complete" };
xkb_compat { include "complete" };
xkb_symbols { include "pc+us+inet(evdev)"
key <FK13> { [ aacute, Aacute ] }; key <FK14> { [ agrave, Agrave ] }; key <FK15> { [ acircumflex, Acircumflex ] };
key <FK16> { [ atilde, Atilde ] }; key <FK17> { [ eacute, Eacute ] }; key <FK18> { [ ecircumflex, Ecircumflex ] };
key <FK19> { [ iacute, Iacute ] }; key <FK20> { [ oacute, Oacute ] }; key <FK21> { [ ocircumflex, Ocircumflex ] };
key <FK22> { [ otilde, Otilde ] }; key <FK23> { [ uacute, Uacute ] }; key <FK24> { [ ccedilla, Ccedilla ] };
key <HKTG> { [ emdash, endash ] };
};
xkb_geometry { include "pc(pc105)" };
};
END
# The window at the screen's corner with no frame, as its pixels are counted.
cat > "/tmp/bardo-qa-openbox-$screen.xml" <<'END'
<openbox_config xmlns="http://openbox.org/3.4/rc">
<keyboard><keybind key="A-F4"><action name="Close"/></keybind></keyboard>
<mouse><context name="Client"><mousebind button="Left" action="Press"><action name="Focus"/></mousebind></context></mouse>
<applications><application class="*"><decor>no</decor>
<position force="yes"><x>0</x><y>0</y></position></application></applications></openbox_config>
END
exec dbus-run-session -- sh -c '
    openbox --replace --config-file "$1" >/dev/null 2>&1 3>&- & shift; sleep 0.3
    /usr/bin/python3.12 "$@" 2>&3 3>&-' sh "/tmp/bardo-qa-openbox-$screen.xml" "$here/play.py" "$@" 3>&2 2>/dev/null
