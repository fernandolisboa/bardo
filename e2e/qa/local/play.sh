#!/bin/sh
# A screen and a session of its own for play.py. See README.md beside it.
here=$(cd "$(dirname "$0")" && pwd)
screen=${BARDO_QA_SCREEN:-90}
[ -e "/tmp/.X$screen-lock" ] || { Xvfb ":$screen" -screen 0 1920x1080x24 >/dev/null 2>&1 & sleep 1; }
export DISPLAY=":$screen" NO_AT_BRIDGE=0 PYTHONUNBUFFERED=1
unset WAYLAND_DISPLAY
# The window at the screen's corner with no frame, as its pixels are counted.
cat > "/tmp/bardo-qa-openbox-$screen.xml" <<'END'
<openbox_config xmlns="http://openbox.org/3.4/rc">
<keyboard><keybind key="A-F4"><action name="Close"/></keybind></keyboard>
<applications><application class="*"><decor>no</decor>
<position force="yes"><x>0</x><y>0</y></position></application></applications></openbox_config>
END
exec dbus-run-session -- sh -c '
    openbox --replace --config-file "$1" >/dev/null 2>&1 & shift; sleep 0.3
    /usr/bin/python3.12 "$@" 2>&3 3>&-' sh "/tmp/bardo-qa-openbox-$screen.xml" "$here/play.py" "$@" 3>&2 2>/dev/null
