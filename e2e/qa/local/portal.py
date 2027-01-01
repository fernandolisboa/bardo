"""The desktop's file window, for play.py: answers Bardo's request with the
path play.py writes in the file BARDO_QA_PORTAL, as the person's choice."""
import os
from pathlib import Path

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

ANSWER = Path(os.environ["BARDO_QA_PORTAL"])
ASKED = ANSWER.with_suffix(".asked")
DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()


class Request(dbus.service.Object):
    @dbus.service.signal("org.freedesktop.portal.Request", signature="ua{sv}")
    def Response(self, code, results):
        pass

    @dbus.service.method("org.freedesktop.portal.Request")
    def Close(self):
        pass


class Portal(dbus.service.Object):
    def asked(self, options, sender):
        token = options.get("handle_token", "t")
        path = f"/org/freedesktop/portal/desktop/request/{sender[1:].replace('.', '_')}/{token}"
        request = Request(bus, path)
        ANSWER.unlink(missing_ok=True)
        ASKED.touch()

        def look():
            if not ANSWER.exists():
                return True
            chosen = [Path(line).as_uri() for line in ANSWER.read_text().splitlines()]
            ANSWER.unlink()
            ASKED.unlink(missing_ok=True)
            request.Response(dbus.UInt32(0), dbus.Dictionary({"uris": dbus.Array(chosen, signature="s")}, signature="sv"))
            return False

        GLib.timeout_add(100, look)
        return dbus.ObjectPath(path)

    @dbus.service.method("org.freedesktop.portal.FileChooser", in_signature="ssa{sv}", out_signature="o", sender_keyword="sender")
    def OpenFile(self, parent, title, options, sender=None):
        return self.asked(options, sender)

    @dbus.service.method("org.freedesktop.portal.FileChooser", in_signature="ssa{sv}", out_signature="o", sender_keyword="sender")
    def SaveFile(self, parent, title, options, sender=None):
        return self.asked(options, sender)

    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="ss", out_signature="v")
    def Get(self, interface, name):
        return dbus.UInt32(4)

    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        return {"version": dbus.UInt32(4)}


for left in (ANSWER, ASKED):
    left.unlink(missing_ok=True)
name = dbus.service.BusName("org.freedesktop.portal.Desktop", bus)
Portal(bus, "/org/freedesktop/portal/desktop")
GLib.MainLoop().run()
