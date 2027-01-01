#!/usr/bin/env python3
"""The file window of this screen: a desktop portal that shows nothing.

Bardo asks the portal for a file to open or a place to save; the answer is the
path `play.py` writes to the file this is started with, for a `choose_file`.
"""

import sys
from pathlib import Path

from gi.repository import Gio, GLib

ANSWER = Path(sys.argv[1])
DESKTOP = "/org/freedesktop/portal/desktop"
FACE = """<node><interface name="org.freedesktop.portal.FileChooser">
<method name="OpenFile"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="a{sv}" direction="in"/>
<arg type="o" direction="out"/></method>
<method name="SaveFile"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="a{sv}" direction="in"/>
<arg type="o" direction="out"/></method>
<property name="version" type="u" access="read"/></interface></node>"""


def asked(bus, sender, _path, _face, method, arguments, call):
    options = arguments.unpack()[2]
    request = f"{DESKTOP}/request/{sender[1:].replace('.', '_')}/{options.get('handle_token', 'bardo')}"
    call.return_value(GLib.Variant("(o)", (request,)))
    # What the window would suggest, for who tries a journey.
    print(method, arguments.unpack()[1], options.get("current_name", ""), flush=True)
    ANSWER.unlink(missing_ok=True)
    ANSWER.with_suffix(".open").write_text(method)

    def answered():
        if not ANSWER.exists():
            return True
        chosen = ANSWER.read_text()
        ANSWER.unlink()
        ANSWER.with_suffix(".open").unlink(missing_ok=True)
        results = {"uris": GLib.Variant("as", [GLib.filename_to_uri(chosen)])}
        bus.emit_signal(sender, request, "org.freedesktop.portal.Request", "Response", GLib.Variant("(ua{sv})", (0, results)))
        return False

    GLib.timeout_add(50, answered)


def owned(bus, _name):
    face = Gio.DBusNodeInfo.new_for_xml(FACE).interfaces[0]
    bus.register_object(DESKTOP, face, asked, lambda *_: GLib.Variant("u", 4), None)


ANSWER.unlink(missing_ok=True)
ANSWER.with_suffix(".open").unlink(missing_ok=True)
Gio.bus_own_name(Gio.BusType.SESSION, "org.freedesktop.portal.Desktop", Gio.BusNameOwnerFlags.NONE, owned, None, None)
GLib.MainLoop().run()
