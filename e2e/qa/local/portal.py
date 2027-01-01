"""The file window of Linux, answered by a path: play.py's `choose_file`.

Bardo asks the desktop portal for a file; this stands in for it on the
session's own bus. It waits for `answer` (a path, or nothing to cancel), which
play.py writes, as Windows' window waits for the user.
"""

import sys
from pathlib import Path

from gi.repository import Gio, GLib

ANSWER = Path(sys.argv[1])
DESKTOP = "/org/freedesktop/portal/desktop"
CHOOSER = Gio.DBusNodeInfo.new_for_xml("""<node>
<interface name="org.freedesktop.portal.FileChooser">
  <method name="OpenFile"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="a{sv}" direction="in"/><arg type="o" direction="out"/></method>
  <method name="SaveFile"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="a{sv}" direction="in"/><arg type="o" direction="out"/></method>
  <property name="version" type="u" access="read"/>
</interface></node>""").interfaces[0]


def call(bus, sender, _path, _interface, _method, arguments, invocation):
    options = arguments.unpack()[2]
    token = options.get("handle_token", "bardo")
    request = f"{DESKTOP}/request/{sender[1:].replace('.', '_')}/{token}"
    invocation.return_value(GLib.Variant("(o)", (request,)))

    def answered():
        if not ANSWER.exists():
            return True
        path = ANSWER.read_text()
        ANSWER.unlink()
        found = {"uris": GLib.Variant("as", [GLib.filename_to_uri(path)])} if path else {}
        bus.emit_signal(sender, request, "org.freedesktop.portal.Request", "Response", GLib.Variant("(ua{sv})", (0 if path else 1, found)))
        return False

    GLib.timeout_add(100, answered)


def ready(bus, _name):
    bus.register_object(DESKTOP, CHOOSER, call, lambda *_: GLib.Variant("u", 4), None)


Gio.bus_own_name(Gio.BusType.SESSION, "org.freedesktop.portal.Desktop", Gio.BusNameOwnerFlags.NONE, ready, None, None)
GLib.MainLoop().run()
