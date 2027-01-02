#!/usr/bin/env python3
"""Plays journeys on Linux, to try one before the Windows runner does.

    e2e/qa/local/play.sh [options] e2e/qa/journeys/search.toml...

It reads the same plan as `crates/e2e/qa-runner` and keeps its rules (a target
is one element, a result must not hold before its step, `until` holds all at
once), on a Bardo under Xvfb whose tree it reads from AT-SPI. What it says is
no evidence: README.md beside it says what it cannot tell.
"""

import argparse
import glob
import hashlib
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import threading
import time
from collections import Counter
from pathlib import Path

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, Gio, GLib  # noqa: E402

# An age, which goes up by itself, in either language.
AGE = re.compile(r"just now|agora há pouco|há \d+ (min|h)\b|\d+ (min|h) ago")

REPOSITORY = Path(__file__).resolve().parents[3]
# What UI Automation calls each of AT-SPI's roles, for a tree of AccessKit's.
TYPES = {
    "button": "Button", "push-button": "Button", "toggle-button": "Button", "page-tab": "TabItem", "page-tab-list": "Tab",
    "scroll-pane": "Pane", "entry": "Edit", "password-text": "Edit", "list-item": "ListItem", "check-box": "CheckBox",
    "radio-button": "RadioButton", "combo-box": "ComboBox", "panel": "Group", "section": "Group", "landmark": "Group",
    "label": "Text", "static": "Text", "heading": "Text", "paragraph": "Text", "link": "Hyperlink", "menu": "Menu",
    "menu-item": "MenuItem", "check-menu-item": "MenuItem", "radio-menu-item": "MenuItem", "slider": "Slider", "image": "Image",
    "progress-bar": "ProgressBar", "level-bar": "ProgressBar", "dialog": "Pane", "alert": "Pane", "frame": "Window",
    "list": "List", "list-box": "List", "table": "Table", "table-row": "DataItem", "table-cell": "DataItem", "separator": "Separator",
    "spin-button": "Spinner", "tool-bar": "ToolBar", "tree": "Tree", "tree-item": "TreeItem", "status-bar": "StatusBar",
    "tool-tip": "ToolTip", "document-frame": "Document", "extended": "Custom", "scroll-bar": "ScrollBar",
}
NICKS = {int(getattr(Atspi.Role, n)): n.lower().replace("_", "-") for n in dir(Atspi.Role) if n.isupper()}
STATES = {n.lower(): int(getattr(Atspi.StateType, n)) for n in dir(Atspi.StateType) if n.isupper()}
KEYS = {"win": "super", "enter": "Return", "escape": "Escape", "tab": "Tab", "space": "space", "backspace": "BackSpace", "delete": "Delete",
        "pageup": "Prior", "pagedown": "Next", "end": "End", "home": "Home", "left": "Left", "up": "Up", "right": "Right", "down": "Down",
        "+": "plus", "-": "minus", "/": "slash", ",": "comma", ".": "period", "?": "question",
        "[": "bracketleft", "]": "bracketright"}


# The one part of a desktop's portal Bardo asks for: its file window.
PORTAL = """<node><interface name="org.freedesktop.portal.FileChooser">
<method name="OpenFile"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="a{sv}" direction="in"/><arg type="o" direction="out"/></method>
<method name="SaveFile"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="a{sv}" direction="in"/><arg type="o" direction="out"/></method>
<property name="version" type="u" access="read"/></interface></node>"""


# The commands that never open Bardo's data, so they also run beside an open one.
BESIDE = ("machine", "set", "file", "disk", "measure", "wait", "write", "sent", "windows-mode")


class Stop(Exception):
    pass


class FileWindow:
    """Stands in for the desktop's file window: a question Bardo asks waits
    here until a step says the path."""

    def __init__(self):
        self.asked, self.bus = [], None
        threading.Thread(target=self._serve, daemon=True).start()

    def _serve(self):
        context = GLib.MainContext.new()
        context.push_thread_default()
        self.bus = Gio.bus_get_sync(Gio.BusType.SESSION)
        face = Gio.DBusNodeInfo.new_for_xml(PORTAL).interfaces[0]
        self.bus.register_object("/org/freedesktop/portal/desktop", face, self._ask, lambda *_: GLib.Variant("u", 4), None)
        self.bus.call_sync("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "RequestName",
                           GLib.Variant("(su)", ("org.freedesktop.portal.Desktop", 4)), None, 0, -1)
        GLib.MainLoop.new(context, False).run()

    def _ask(self, _bus, sender, _path, _face, _method, given, call):
        token = given.unpack()[2].get("handle_token", "t")
        handle = f"/org/freedesktop/portal/desktop/request/{sender[1:].replace('.', '_')}/{token}"
        call.return_value(GLib.Variant("(o)", (handle,)))
        self.asked.append((sender, handle))

    def choose(self, path):
        """Chooses `path` (or several, each in quotes, as Windows' own window takes them), or cancels with none."""
        until = time.time() + 5
        while not self.asked:
            if time.time() > until:
                raise Stop("no file window is open")
            time.sleep(0.05)
        time.sleep(0.2)
        sender, handle = self.asked.pop(0)
        paths = re.findall('"([^"]+)"', path or "") or (path or "").splitlines() or [path]
        found = {"uris": GLib.Variant("as", [GLib.filename_to_uri(one) for one in paths])} if path else {}
        self.bus.emit_signal(sender, handle, "org.freedesktop.portal.Request", "Response", GLib.Variant("(ua{sv})", (0 if path else 1, found)))


def words(target):
    if isinstance(target, str):
        return f"“{target}”"
    what = f"“{target['name']}”" if target.get("name") is not None else f"“{target['starts']}…”" if target.get("starts") else f"“…{target['contains']}…”" if target.get("contains") else "anything"
    role = f"{target['role']} " if target.get("role") else ""
    nth = f" number {target['nth']}" if target.get("nth") else ""
    within = f" in {words(target['within'])}" if target.get("within") else ""
    return f"{role}{what}{nth}{within}"


class Node:
    __slots__ = ("depth", "type", "name", "x", "y", "w", "h", "states", "does", "path", "about")

    def middle(self, at=None):
        across, down = at or (0.5, 0.5)
        return self.x + round(across * (self.w - 1)), self.y + round(down * (self.h - 1))

    @property
    def state(self):
        if "toggle" in self.does:
            return "On" if self.states & {"checked", "pressed"} else "Off"
        if "selectable" in self.states or "selected" in self.states:
            return "selected" if "selected" in self.states else "not selected"
        return None

    def line(self):
        marks = [self.state or "", "focused" if "focused" in self.states else "", "" if "invoke" in self.does or self.type != "Button" else "off"]
        marks = " ".join(mark for mark in marks if mark)
        return f"{'  ' * self.depth}{self.type} “{self.name}” {self.x},{self.y} {self.w}x{self.h}{' ' + marks if marks else ''}"


class Tree:
    """Bardo's tree, read whole with one call, its boxes with one each."""

    def __init__(self, pid):
        session = Gio.bus_get_sync(Gio.BusType.SESSION)
        session.call_sync("org.a11y.Bus", "/org/a11y/bus", "org.freedesktop.DBus.Properties", "Set",
                          GLib.Variant("(ssv)", ("org.a11y.Status", "IsEnabled", GLib.Variant("b", True))), None, 0, -1)
        flags = Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION
        # Bardo ended by force may take the accessibility bus with it: for a
        # moment its address is the one that is gone.
        for again in range(20):
            address = session.call_sync("org.a11y.Bus", "/org/a11y/bus", "org.a11y.Bus", "GetAddress", None, None, 0, -1).unpack()[0]
            try:
                self.bus = Gio.DBusConnection.new_for_address_sync(address, flags)
                break
            except GLib.Error:
                if again == 19:
                    raise
                time.sleep(0.5)
        self.pid, self.name = pid, None

    def _call(self, name, path, interface, method, arguments=None):
        return self.bus.call_sync(name, path, interface, method, arguments, None, 0, 5000)

    def _find(self):
        dbus = ("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus")
        for name in self._call(*dbus, "ListNames").unpack()[0]:
            if not name.startswith(":"):
                continue
            try:
                if self._call(*dbus, "GetConnectionUnixProcessID", GLib.Variant("(s)", (name,))).unpack()[0] == self.pid:
                    self.name = name
                    return True
            except GLib.Error:
                pass
        return False

    def all(self, origin=(0, 0)):
        if self.name is None and not self._find():
            return []
        try:
            items = self._call(self.name, "/org/a11y/atspi/cache", "org.a11y.atspi.Cache", "GetItems").unpack()[0]
        except GLib.Error:
            return []
        kids, by = {}, {}
        for (_, path), _, (_, parent), index, _, faces, name, role, _, states in items:
            one = Node()
            bits = states[0] | (states[1] << 32 if len(states) > 1 else 0)
            one.states = {state for state, bit in STATES.items() if bits >> bit & 1}
            nick = NICKS.get(role, "unknown")
            one.type, one.name, one.path, one.about = TYPES.get(nick, nick), name, path, ""
            one.does = {"invoke"} if "org.a11y.atspi.Action" in faces else set()
            if nick in ("toggle-button", "check-box", "check-menu-item") or "checkable" in one.states:
                # As UI Automation has it: nothing there tells a choice that is off.
                one.does = {"toggle"}
            one.x = one.y = one.w = one.h = 0
            by[path] = one
            kids.setdefault(parent, []).append((index, path))
        # The boxes, all asked at once.
        left = [len(by)]
        loop = GLib.MainLoop()

        def came(_bus, result, one):
            try:
                one.x, one.y, one.w, one.h = self.bus.call_finish(result).unpack()[0]
            except GLib.Error:
                pass
            left[0] -= 1
            if left[0] == 0:
                loop.quit()

        for path, one in by.items():
            self.bus.call(self.name, path, "org.a11y.atspi.Component", "GetExtents", GLib.Variant("(u)", (1,)), None, 0, 5000, None, came, one)
        if by:
            loop.run()
        out = []

        def walk(path, depth):
            for _, kid in sorted(kids.get(path, [])):
                if kid in by and kid != path:
                    by[kid].depth = depth
                    out.append(by[kid])
                    walk(kid, depth + 1)

        walk("/org/a11y/atspi/accessible/root", 0)
        return out

    def value(self, node):
        try:
            count = self._call(self.name, node.path, "org.freedesktop.DBus.Properties", "Get",
                               GLib.Variant("(ss)", ("org.a11y.atspi.Text", "CharacterCount"))).unpack()[0]
            return self._call(self.name, node.path, "org.a11y.atspi.Text", "GetText", GLib.Variant("(ii)", (0, count))).unpack()[0]
        except GLib.Error:
            return None


def find(nodes, target):
    if isinstance(target, str):
        target = {"name": target}
    among = nodes
    if target.get("within"):
        among, seen = [], set()
        for outer in find(nodes, target["within"]):
            at = next(i for i, node in enumerate(nodes) if node is outer) + 1
            while at < len(nodes) and nodes[at].depth > outer.depth:
                if at not in seen:
                    seen.add(at)
                    among.append(nodes[at])
                at += 1
    found = [node for node in among
             if (target.get("name") is None or node.name == target["name"])
             and (target.get("starts") is None or node.name.startswith(target["starts"]))
             and (target.get("contains") is None or target["contains"] in node.name)
             and (target.get("role") is None or node.type.lower() == target["role"].lower())]
    if target.get("nth"):
        return found[target["nth"] - 1:target["nth"]]
    return found


def empty(folder):
    """What an ended program still writes as its folder goes is waited for."""
    for _ in range(20):
        shutil.rmtree(folder, ignore_errors=True)
        if not folder.exists():
            return
        time.sleep(0.25)
    raise SystemExit(f"{folder} does not go: is a Bardo of an earlier run still open on it?")


class Adopted:
    """A process this one did not start, asked as `Popen` is."""
    def __init__(self, pid):
        self.pid, self.returncode = pid, None

    def poll(self):
        try:
            state = Path(f"/proc/{self.pid}/stat").read_text().rsplit(")", 1)[1].split()[0]
        except OSError:
            state = "Z"
        return 0 if state == "Z" else None

    def wait(self, timeout=20):
        until = time.time() + timeout
        while self.poll() is None:
            if time.time() > until:
                raise subprocess.TimeoutExpired("bardo", timeout)
            time.sleep(0.05)
        return 0

    def kill(self):
        os.kill(self.pid, 9)


class Player:
    def __init__(self, options, run):
        self.options, self.run = options, run
        self.home = options.work / run["name"]
        self.program = options.work / "program"
        self.cassettes = self.home / "cassettes"
        self.env = dict(os.environ, HOME=str(self.home), XDG_DATA_HOME=str(self.home / "data"), XDG_CONFIG_HOME=str(self.home / "config"),
                        BARDO_FFMPEG_DIR=str(options.ffmpeg), BARDO_MODELS_DIR=str(REPOSITORY / ".models"), BARDO_QA_RUN="1", BARDO_QA_CASSETTES=str(self.cassettes), BARDO_QA_SECRETS=str(self.home / "secrets.json"))
        self.bardo = self.agent = self.tree = self.window = None
        self.put_away = False
        self.shots = options.shots / run["name"]
        self.cannot = []

    # The stage

    def command(self, *arguments):
        done = subprocess.run([self.program / "bardo-e2e", *map(self.fill, arguments)], env=self.env, cwd=REPOSITORY, capture_output=True, text=True)
        if done.returncode:
            raise Stop(f"bardo-e2e {' '.join(arguments)} failed: {done.stderr.strip()[-800:]}")
        if arguments[0] == "agent" and arguments[1] != "off" and (self.agent is None or self.agent.poll() is not None):
            # Windows' Task Scheduler starts it; here nothing does. It ends by itself once it is off.
            self.agent = subprocess.Popen([self.program / "bardo", "--agent"], env=self.env, cwd=self.home, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return done.stdout

    def set(self):
        """As `Stage.Set`, with the seed kept between tries."""
        run, kept = self.run, self.options.work / "seeds"
        # Two preparations can start alike for longer than a name may be.
        wanted = json.dumps([run["seed"], run["prepare"]])
        key = f"{run['seed']}-{hashlib.sha256(wanted.encode()).hexdigest()[:16]}"
        bare = kept / f"{self.options.home.name}-bare.tar"
        states = max((one.stat().st_mtime for folder in ("states", "plans")
                      for one in (REPOSITORY / "e2e/qa" / folder).rglob("*")), default=0)
        program = max((self.program / name).stat().st_mtime for name in ("bardo", "bardo-e2e"))
        empty(self.home)
        seed = kept / f"{self.options.home.name}-{key}.tar"
        if not seed.exists() or (not self.options.keep_seeds and seed.stat().st_mtime < max(program, states)):
            kept.mkdir(parents=True, exist_ok=True)
            # Paths in the database are whole, so a seed is made where it is used.
            place, home = self.options.home, self.home
            shutil.rmtree(place, ignore_errors=True)
            self._at(place)
            (place / "config").mkdir(parents=True)
            (place / "config/user-dirs.dirs").write_text('XDG_DOCUMENTS_DIR="$HOME/Documents"\nXDG_VIDEOS_DIR="$HOME/Videos"\n')
            if run["seed"] != "first-start":
                self.command("cassettes", "pack", str(self.cassettes), *run["cassettes"])
                if run["seed"] == "showcase" and bare.exists() and bare.stat().st_mtime > program:
                    subprocess.run(["tar", "-xf", bare, "-C", place], check=True)
                elif run["seed"] == "showcase":
                    self.command("seed-showcase")
                    subprocess.run(["tar", "-cf", bare, "-C", place, "."], check=True)
                for command in run["prepare"]:
                    self.command(*command)
            shutil.rmtree(self.cassettes, ignore_errors=True)
            subprocess.run(["tar", "-cf", seed, "-C", place, "."], check=True)
            self._at(home)
        self._at(self.options.home)
        empty(self.home)
        self.home.mkdir(parents=True)
        subprocess.run(["tar", "-xf", seed, "-C", self.home], check=True)
        (self.home / "work").mkdir(exist_ok=True)
        # The browser of this screen: it notes each page and shows none.
        browser = self.home / "bin/xdg-open"
        browser.parent.mkdir(exist_ok=True)
        browser.write_text('#!/bin/sh\necho "$1" >> "$BARDO_QA_OPENED"\n')
        browser.chmod(0o755)
        # Links, so a journey that takes a model away takes it from itself alone.
        (self.home / "models").mkdir(exist_ok=True)
        for model in (REPOSITORY / ".models").glob("*"):
            (self.home / "models" / model.name).symlink_to(model)
        self.env["BARDO_MODELS_DIR"] = str(self.home / "models")
        shutil.rmtree(self.cassettes, ignore_errors=True)
        self.command("cassettes", "pack", str(self.cassettes), *run["cassettes"])
        if run["seed"] != "first-start":
            look = run["look"]
            self.command("look", look["theme"], look["style"], look["language"], look["interface"])

    def _at(self, home):
        self.home, self.cassettes = home, home / "cassettes"
        # A plan is played by its stand-in alone, never by the program of whoever plays.
        theirs = [one for one in os.environ["PATH"].split(":") if not any((Path(one) / name).exists() for name in ("claude", "agy", "codex"))]
        self.env.update(HOME=str(home), XDG_DATA_HOME=str(home / "data"), XDG_CONFIG_HOME=str(home / "config"),
                        BARDO_QA_RUN="1", BARDO_QA_CASSETTES=str(self.cassettes), BARDO_QA_SECRETS=str(home / "secrets.json"), BARDO_QA_OPENED=str(home / "opened.txt"),
                        PATH=":".join([str(home / "bin"), *theirs]))

    def fill(self, text):
        places = {"{program}": self.program, "{exports}": self.home / "Videos/Bardo", "{data}": self.home / "data/Bardo Dev", "{local}": self.home / "data/Bardo Dev", "{logs}": self.home / "data/Bardo Dev/logs", "{projects}": self.home / "Documents/Bardo Dev", "{documents}": self.home / "Documents",
                  "{work}": self.home / "work", "{models}": self.home / "models", "{repository}": REPOSITORY, "{cassettes}": self.cassettes, "{log}": self.cassettes / "requests.jsonl"}
        for name, place in places.items():
            text = str(text).replace(name, str(place))
        return text

    def requests(self):
        log = self.cassettes / "requests.jsonl"
        out = []
        for line in log.read_text().splitlines() if log.exists() else []:
            try:
                out.append(json.loads(line))
            except ValueError:
                pass
        return out

    def asked(self, cassette):
        return len({one["played"]["play"] for one in self.requests() if one.get("played") and one["played"]["cassette"] == cassette})

    # The window

    def x(self, *arguments):
        return subprocess.run(["xdotool", *map(str, arguments)], capture_output=True, text=True).stdout

    def open(self):
        if self.bardo:
            raise Stop("Bardo is open already")
        self.bardo = subprocess.Popen([self.program / "bardo"], env=self.env | {name: self.fill(value) for name, value in self.run["environment"].items()}, cwd=self.home, stdout=open(self.home / "bardo.log", "a"), stderr=subprocess.STDOUT)
        self.opened()

    def again(self):
        """The Bardo that started itself again, as after a restore."""
        if self.bardo:
            raise Stop("Bardo is open already")
        until, program = time.time() + 30, str(self.program / "bardo")
        while time.time() < until and not self.bardo:
            for place in Path("/proc").glob("[0-9]*"):
                try:
                    if os.readlink(place / "exe") == program and f"HOME={self.home}".encode() in (place / "environ").read_bytes().split(b"\0"):
                        self.bardo = Adopted(int(place.name))
                except OSError:
                    pass
            time.sleep(0.1)
        if not self.bardo:
            raise Stop("Bardo did not start again within 30 s")
        self.opened()

    def opened(self):
        self.tree = Tree(self.bardo.pid)
        until = time.time() + 40
        while not (found := self.x("search", "--onlyvisible", "--pid", self.bardo.pid).split()):
            if time.time() > until or self.bardo.poll() is not None:
                raise Stop(f"no window: {(self.home / 'bardo.log').read_text()[-600:]}")
            time.sleep(0.1)
        self.window = found[-1]
        self.x("windowactivate", "--sync", self.window)
        self.resize(self.run["window"]["width"], self.run["window"]["height"])
        while len(self.tree.all()) < 3:
            if time.time() > until:
                raise Stop("no tree")
            self.jog()
            time.sleep(0.1)
        self.settle()
        self.hold_keyboard()
        if self.run["leave_offers"]:
            return
        was = None
        for _ in range(8 if self.put_away else 12):
            offer = [node for node in self.nodes() if node.name == self.run["not_now"]]
            # The tree may still say where it stood before the window took its size.
            if offer and offer[0].x < self.size[0] and offer[0].y < self.size[1]:
                # The card comes up while the screen is still being laid out:
                # a press before it rests goes to what is under it.
                if offer[0].middle() == was:
                    self.press_at(was)
                    self.put_away = True
                    # A Bardo still loading takes the press seconds later, and
                    # a key sent behind it goes to the card that is leaving.
                    until = time.time() + 20
                    while any(node.name == self.run["not_now"] for node in self.nodes()) and time.time() < until:
                        self.jog()
                        time.sleep(0.2)
                    # `jog` moves the pointer, and a list that opens under it would light that row.
                    self.point(self.size[0] - 3, self.size[1] - 3)
                    time.sleep(1)
                    break
                was = offer[0].middle()
            self.jog()
            time.sleep(0.25)
        self.settle()
        self.hold_keyboard()

    def resize(self, width, height):
        self.x("windowsize", "--sync", self.window, width, height, "windowmove", self.window, 0, 0)
        self.size = (width, height)
        time.sleep(0.3)

    def point(self, x, y):
        self.x("mousemove", x, y)

    def hold_keyboard(self):
        """Gives Bardo the keyboard, which the window manager may still hold after the first try: every key would be lost."""
        until = time.time() + 10
        while self.x("getwindowfocus").strip() != str(self.window):
            if time.time() > until:
                raise Stop("the window does not get the keyboard")
            self.x("windowactivate", self.window)
            time.sleep(0.2)

    def jog(self):
        """Bardo under Xvfb may draw only when something comes in."""
        self.x("mousemove_relative", 1, 0, "mousemove_relative", "--", -1, 0)

    def nodes(self):
        if not self.bardo:
            raise Stop("Bardo is closed")
        if self.bardo.poll() is not None:
            raise Stop(f"Bardo closed by itself, with {self.bardo.returncode}: {(self.home / 'bardo.log').read_text()[-900:]}")
        return self.tree.all()

    def settle(self, most=2.5):
        until, before = time.time() + most, None
        while time.time() < until:
            self.jog()
            now = [(node.name, node.x, node.y, node.state) for node in self.nodes()]
            if now == before:
                return
            before = now
            time.sleep(0.12)

    def kill(self):
        if self.bardo and self.bardo.poll() is None:
            self.bardo.kill()
            self.bardo.wait()
            # An ffmpeg of its own outlives it, and slows the journeys after.
            for one in Path("/proc").glob("[0-9]*"):
                try:
                    if (one / "comm").read_text().strip() == "ffmpeg" and os.readlink(one / "cwd").startswith(str(self.home)):
                        os.kill(int(one.name), signal.SIGKILL)
                except OSError:
                    pass
        self.bardo = self.tree = None

    def picture(self, name):
        self.shots.mkdir(parents=True, exist_ok=True)
        path = self.shots / f"{name}.png"
        subprocess.run(["import", "-window", self.window, path], check=False)
        return path

    def pixels(self):
        return subprocess.run(["import", "-silent", "-window", self.window, "rgb:-"], capture_output=True).stdout

    def changed(self, before, most=4):
        """Waits for the picture to change, then for it to stand still."""
        until, seen, changed = time.time() + most, before, False
        while time.time() < until:
            self.jog()
            time.sleep(0.15)
            now = self.pixels()
            if changed and now == seen:
                break
            changed = changed or now != before
            seen = now
        return changed

    def still(self, most=1.5):
        """The tree can be ahead of what is drawn; what turns for good is not waited for."""
        until, before = time.time() + most, None
        while time.time() < until:
            self.jog()
            time.sleep(0.15)
            now = self.pixels()
            if now == before:
                return
            before = now

    def standing(self):
        alike = Counter(f"{node.type} “{AGE.sub('…', node.name or '')}” {node.state}" for node in self.nodes() if node.type != "ToolTip")
        return {f"{said} ({n + 1})" for said, times in alike.items() for n in range(times)}

    # Acting

    def one(self, target):
        until = time.time() + 10
        while True:
            found = find(self.nodes(), target)
            if len(found) == 1:
                return found[0]
            if len(found) > 1:
                raise Stop(f"{words(target)} names {len(found)} elements")
            if time.time() > until:
                raise Stop(f"{words(target)} is not in the tree")
            self.jog()
            time.sleep(0.1)

    def rested(self, target):
        """Where to press it, once it is there twice in a row: a list just
        rolled, or a card whose text comes in, moves it a little later."""
        spot = self.reach(target)
        at = target.get("at") if isinstance(target, dict) else None
        if at and target.get("role") == "window":
            return spot
        for _ in range(8):
            self.jog()
            time.sleep(0.05)
            node = self.one(target)
            if node.depth == 0 or node.middle(at) == spot:
                break
            spot = self.reach(target)
        return spot

    def reach(self, target):
        at = target.get("at") if isinstance(target, dict) else None
        if at and target.get("role") == "window":
            # Its own node says no size here.
            return tuple(round(part * side) for part, side in zip(at, self.size))
        node = self.one(target)
        width, height = self.size
        # The window itself: the tree does not say where it is.
        if node.depth == 0:
            across, down = at or (0.5, 0.5)
            return round(across * (width - 1)), round(down * (height - 1))
        x, y = node.middle(at)
        # The wheel of the step before may still be rolling the page.
        for _ in range(12):
            time.sleep(0.2)
            self.jog()
            was, (x, y) = (x, y), self.one(target).middle(at)
            if (x, y) == was:
                break
        # A page may end under a stage's bars, which end at 275 at most. What
        # stands in a bar, or at the top of its page, does not move.
        top, bottom = 275, height - 120
        # The title bar's come first in the tree; what else is there is rolled
        # under it.
        names = [other.type for other in self.nodes()]
        title = names.index("TabItem") if "TabItem" in names else len(names)
        on_it = node.y >= 0 and y < 32 and any(other.path == node.path for other in self.nodes()[:title])
        # A list that hangs from the title bar closes with a wheel beside it, and
        # has its buttons under what rolls in it.
        pane = next((other for other in self.nodes() if other.type == "Pane" and 30 <= other.y < 50 and other.x <= x < other.x + other.w and y >= 50), None)
        hangs = pane and y < min(top, pane.y + pane.h)
        under = pane and pane.w < width // 2 and node.type != "Button" and y >= pane.y + pane.h - 95
        # A panel that rolls under another control: as far as that one.
        above = target.get("above") if isinstance(target, dict) else None
        if above:
            # No stage's bars stand over it, only the panel's own head.
            top, bottom = 120, self.one(above).y - 12
        if under:
            top, bottom = 50, pane.y + pane.h - 95
        # A page's own tabs may have rolled under its header, which ends at 105 at most.
        elif top <= y < bottom or node.type == "MenuItem" or (node.type == "TabItem" and 105 <= y < height) or on_it or hangs:
            return x, y
        # Lower down and at the window's right edge next: a box that rolls by
        # itself keeps the wheel over it, and the page around it goes on beyond.
        # Never for a small one in sight: it may be in a list that closes when
        # left.
        column = min(max(x, 4), width - 4)
        # A Bardo busy with something else may take the wheel late: once more then.
        for spot in ((column, bottom - 60),) * 3 if above else ((column, pane.y + pane.h // 2),) if under else ((column, height // 2), (column, height * 4 // 5), (width - 10, height // 2)):
            self.point(*spot)
            time.sleep(0.3)
            up, still, untouched = y < top, 0, self.pixels()
            for roll in range(200):
                self.x("click", "--repeat", 1 if roll == 0 else 2, 4 if up else 5)
                time.sleep(0.15)
                self.jog()
                was = (x, y)
                x, y = self.one(target).middle(at)
                # A Bardo short of processor moves a little after the wheel.
                for _ in range(12 if roll == 0 else 0):
                    if (x, y) != was:
                        break
                    time.sleep(0.15)
                    self.jog()
                    x, y = self.one(target).middle(at)
                if roll == 0 and (x, y) == was:
                    # It rolled what lies beside: back, as it was. What is at its
                    # end already did not move, and a caret that blinks is not it.
                    row, now = 3 * width, self.pixels()
                    if sum(untouched[i:i + row] != now[i:i + row] for i in range(0, len(now), row)) > 40:
                        self.x("click", 5 if up else 4)
                        time.sleep(0.3)
                        self.jog()
                        # It stood at its end, and only a light had changed.
                        if self.one(target).middle(at) != was:
                            self.x("click", 4 if up else 5)
                    break
                still = still + 1 if (x, y) == was else 0
                if still == (4 if 0 <= y < height else 15) or top <= y < bottom or (y < top) != up:
                    break
            self.settle(1)
            x, y = self.one(target).middle(at)
            if top <= y < bottom or (0 <= y < (bottom + 12 if above else height) and node.h < 100):
                break
        # Where it stands, not where the last frame it was read from had it.
        for _ in range(25):
            was = (x, y)
            self.jog()
            time.sleep(0.2)
            x, y = self.one(target).middle(at)
            if was == (x, y):
                break
        else:
            raise Stop(f"{words(target)} does not stand still")
        if not (0 <= x < width and 0 <= y < height):
            raise Stop(f"{words(target)} is at {x}, {y}, out of the window, and the wheel does not bring it")
        if above and y >= bottom + 12:
            raise Stop(f"{words(target)} is at {x}, {y}, under {words(above)}, and the wheel does not bring it")
        return x, y

    def press_at(self, spot, button=1, times=1):
        self.point(*spot)
        time.sleep(0.05)
        self.x("click", "--repeat", times, "--delay", 60, button)

    def keys(self, keys):
        # A window manager that is busy may not have given Bardo the keyboard.
        if self.x("getwindowfocus").strip() != self.window:
            self.x("windowactivate", self.window)
            time.sleep(0.2)
        plus = keys == "+" or keys.endswith("++")
        parts = [part for part in (keys[:-1] if plus else keys).split("+") if part] + (["+"] if plus else [])
        self.x("key", "--clearmodifiers", "+".join(KEYS.get(part, part.upper() if re.fullmatch(r"f\d+", part) else part) for part in parts))

    def busy(self, seconds):
        """The share of a processor Bardo's window takes, over that long."""
        def spent():
            fields = open(f"/proc/{self.bardo.pid}/task/{self.bardo.pid}/stat").read().rsplit(")", 1)[1].split()
            return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")
        was = spent()
        time.sleep(seconds)
        return (spent() - was) / seconds

    def write(self, text):
        for at, line in enumerate(self.fill(text).split("\n")):
            if at:
                self.keys("enter")
            if line:
                self.x("type", "--delay", 12, "--", line)
        # What a field holds cannot be read here, so its list gets the time
        # the journey gives it with a `field` condition.
        time.sleep(0.5)
        # A debug build may take seconds to draw a long text: until the thread
        # of its window rests, none of it is on screen.
        # Other Bardos may leave it less than half a processor meanwhile.
        until, rests = time.time() + 60, 0
        while rests < 2 and time.time() < until:
            rests = rests + 1 if self.busy(0.4) < 0.15 else 0

    def act(self, step):
        off = step.get("away") or (0, 0)
        if step.get("click"):
            x, y = self.rested(step["click"])
            self.press_at((x + off[0], y + off[1]))
            if again := step.get("again"):
                time.sleep(again)
                self.press_at((x + off[0], y + off[1]))
        elif step.get("double_click"):
            self.press_at(self.rested(step["double_click"]), times=2)
        elif step.get("right_click"):
            self.press_at(self.reach(step["right_click"]), button=3)
        elif step.get("shift_click"):
            spot = self.reach(step["shift_click"])
            self.x("keydown", "shift")
            self.press_at(spot)
            self.x("keyup", "shift")
        elif step.get("hover"):
            x, y = self.reach(step["hover"])
            self.point(x + off[0], y + off[1])
            time.sleep(0.8)  # a tooltip comes half a second after the pointer
        elif step.get("drag"):
            x, y = self.reach(step["drag"]["from"])
            to = self.reach(step["drag"]["to"]) if step["drag"].get("to") else (x + step["drag"]["by"][0], y + step["drag"]["by"][1])
            self.point(x, y)
            if held := step["drag"].get("holding"):
                self.x("keydown", held)
            self.x("mousedown", 1)
            for n in range(1, 13):
                self.point(x + (to[0] - x) * n // 12, y + (to[1] - y) * n // 12)
                time.sleep(0.02)
            time.sleep(0.15 + (step["drag"].get("rest") or 0))
            if step["drag"].get("rest"):
                self.picture(f"{self.at}-held")
            self.x("mouseup", 1)
            if held:
                self.x("keyup", held)
        elif step.get("wheel"):
            notches = step["wheel"]["notches"]
            self.point(*self.reach(step["wheel"]["over"]))
            self.x("click", "--repeat", abs(notches), "--delay", 20, 4 if notches > 0 else 5)
            self.settle(10)
        elif step.get("press") == "escape" and self.options.files_window.asked:
            self.options.files_window.choose("")
        elif step.get("press"):
            self.keys(step["press"])
            if again := step.get("again"):
                time.sleep(again)
                self.keys(step["press"])
        elif step.get("type"):
            self.write(step["type"])
        elif step.get("fill"):
            # Under load the virtual screen may keep an old picture: once more.
            for _ in range(2):
                self.press_at(self.rested(step["fill"]["field"]))
                self.settle(1)
                stood = self.pixels()
                self.keys("ctrl+a")
                self.write(step["fill"]["text"]) if step["fill"]["text"] else self.keys("backspace")
                if self.changed(stood):
                    break
        elif step.get("resize"):
            self.resize(*step["resize"])
        elif step.get("harness"):
            # The runner on Windows holds to this, and a journey that does not would stop only there.
            if self.bardo and step["harness"][0] not in BESIDE:
                raise Stop(f"bardo-e2e {step['harness'][0]} needs Bardo closed")
            self.command(*step["harness"])
        elif step.get("beside"):
            self.command(*step["beside"])
        elif step.get("bardo") == "open":
            self.open()
        elif step.get("bardo") == "again":
            self.again()
        elif step.get("bardo") == "kill":
            self.kill()
        elif step.get("bardo") == "close":
            self.x("key", "alt+F4")
            if not step["until"]:
                try:
                    self.bardo.wait(20)
                except subprocess.TimeoutExpired:
                    raise Stop("Bardo did not close within 20 s") from None
                self.bardo = None
        elif step.get("choose_file") is not None:
            self.options.files_window.choose(self.fill(step["choose_file"]))
        elif step.get("places"):
            raise Cannot("scan codes are for the Windows runner")

    # Reading

    def told(self, condition, value):
        if value is None:
            return False
        if condition.get("is") is not None:
            return value == self.fill(condition["is"])
        return condition.get("holds") is None or self.fill(condition["holds"]) in value

    def read(self, condition):
        if condition.get("query"):
            value = json.loads(self.command("query", condition["query"]))
            value = None if value is None else value if isinstance(value, str) else json.dumps(value)
            return self.told(condition, value), f"{condition['query']} gives {value!r}"
        if condition.get("file"):
            files = glob.glob(self.fill(condition["file"]), recursive=True)
            return bool(files) and (condition.get("holds") is None or any(self.told(condition, Path(one).read_text()) for one in files)), f"no file {condition['file']}"
        if condition.get("no_file"):
            files = glob.glob(self.fill(condition["no_file"]), recursive=True)
            return not files, f"{files[0] if files else None} is still there"
        if condition.get("asked"):
            times = self.asked(condition["asked"]) - self.before.get(condition["asked"], 0)
            return times == condition["times"] if condition.get("times") is not None else times > 0, f"{condition['asked']} was asked {times} times"
        if condition.get("closed"):
            if self.bardo and self.bardo.poll() is None:
                return False, "Bardo is still open"
            self.bardo = None
            return True, ""
        if condition.get("window") == "file":
            return bool(self.options.files_window.asked), "no file window is open"
        if re.fullmatch(r"\d+x\d+", condition.get("window") or ""):
            return condition["window"] == "{}x{}".format(*self.size), f"the window is {self.size}"
        if condition.get("window"):
            raise Cannot("only Windows has a title bar and borders to try")
        if condition.get("opened"):
            opened = self.home / "opened.txt"
            return opened.exists() and self.fill(condition["opened"]) in opened.read_text(), f"nothing opened {condition['opened']}"
        kind = next(kind for kind in ("shows", "hides", "chosen", "off", "on", "field") if condition.get(kind))
        target = condition[kind]
        found = find(self.nodes(), target)
        if kind == "shows":
            return bool(found), f"{words(target)} does not show"
        if kind == "hides":
            return not found, f"{words(target)} still shows"
        if len(found) != 1:
            return False, f"{words(target)} names {len(found)} elements"
        if kind == "chosen":
            return found[0].state in ("selected", "On"), f"{words(target)} is not the chosen one"
        if kind == "off":
            return found[0].type == "Button" and "invoke" not in found[0].does, f"{words(target)} is not off"
        if kind == "on":
            return found[0].type == "Button" and "invoke" in found[0].does, f"{words(target)} is off"
        value = self.tree.value(found[0])
        if value is None:
            self.cannot.append(f"what {words(target)} holds")
            return True, ""
        return self.told(condition, value), f"{words(target)} has {value!r}"

    def take(self, step):
        lives = bool(step.get("bardo") or step.get("harness"))
        acts = any(step.get(one) is not None for one in ("click", "double_click", "right_click", "shift_click", "hover", "drag", "wheel", "press", "type", "fill", "places", "choose_file", "resize"))
        fields = len(self.cannot)
        if acts and step["until"] and all(self.read(one)[0] for one in step["until"]) and len(self.cannot) == fields:
            raise Stop("what it waits for held before it: it would prove nothing")
        before = self.pixels() if step.get("only_the_picture") else None
        stood = self.standing() if step.get("nothing_happens") else None
        self.act(step)
        until = time.time() + step["within"]
        while seen := next((why for holds, why in map(self.read, step["until"]) if not holds), None):
            if time.time() > until:
                raise Stop(f"after {step['within']} s, {seen}")
            if self.bardo:
                self.jog()
            time.sleep(0.08)
        if self.bardo and len(self.cannot) > fields:
            # What a field holds can't be read here: what was typed has arrived once the rest holds for a while.
            held = time.time()
            while time.time() < held + 1:
                self.jog()
                time.sleep(0.15)
                if wrong := next((why for holds, why in map(self.read, step["until"]) if not holds), None):
                    held = time.time()
                    if held > until:
                        raise Stop(wrong)
        if self.bardo and step["evidence"] and any(one.get(what) is not None for one in step["until"] for what in ("query", "asked", "file")):
            # What is saved is known here before the screen hears of it.
            held = time.time()
            while time.time() < held + 2:
                self.jog()
                time.sleep(0.15)
            if wrong := next((why for holds, why in map(self.read, step["until"]) if not holds), None):
                raise Stop(wrong)
        if self.bardo and (step["evidence"] or not step["until"]):
            if step["evidence"]:
                # Without a graphics card the next frame may still be on its way.
                time.sleep(1)
            self.settle()
        # What a `hover` shows may stand in view already.
        if before is not None and not self.changed(before, *([] if step.get("hover") else [step["within"]])) and not step.get("hover"):
            raise Stop("nothing changed on screen")
        if stood is not None:
            time.sleep(1)
            if other := stood ^ self.standing():
                raise Stop(f"something happened: {min(other)} was not as it was")

    def play(self):
        # A journey may take the computer to another zone: the next file starts in this one.
        zone = Path("/etc/localtime")
        zone = zone, os.readlink(zone) if zone.is_symlink() else None
        try:
            return self._play()
        finally:
            if self.agent:
                self.agent.kill()
                self.agent.wait()
            if zone[1] and os.readlink(zone[0]) != zone[1]:
                zone[0].unlink()
                zone[0].symlink_to(zone[1])

    def _play(self):
        bad = []
        self.set()
        for journey in self.run["journeys"]:
            if self.options.only and journey["id"] not in self.options.only:
                continue
            self.before = {one.split(":")[0]: self.asked(one.split(":")[0]) for one in self.run["cassettes"]}
            began, at, stopped, steps = time.time(), 0, None, journey["step"]
            for old in self.shots.glob(f"{journey['id']}-*"):
                if re.match(r"\d\d|stopped|end", old.name[len(journey["id"]) + 1:]):
                    old.unlink()
            try:
                self.open()
                for at, step in enumerate(steps):
                    self.at = f"{journey['id']}-{at + 1:02}"
                    self.take(step)
                    if self.options.steps and self.bardo and self.bardo.poll() is None:
                        self.settle()
                        self.picture(f"{journey['id']}-step-{at + 1:02}")
                        self.tell(self.shots / f"{journey['id']}-step-{at + 1:02}.txt")
                    for evidence in step["evidence"]:
                        for holds, why in map(self.read, evidence["expect"]):
                            if not holds and (journey.get("must_stop") or "\0") not in why:
                                bad.append(f"{journey['id']} {evidence['check']}: {why}")
                                print("   broke:", bad[-1])
                        for pattern in evidence["files"]:
                            found = [Path(one) for one in glob.glob(self.fill(pattern), recursive=True)]
                            self.shots.mkdir(parents=True, exist_ok=True)
                            for one in found:
                                if one.is_file() and one.stat().st_size < 1 << 20:
                                    shutil.copy(one, self.shots / f"{journey['id']}-{at + 1:02}-{evidence['check']}-{one.name}")
                            if not found:
                                bad.append(f"{journey['id']} {evidence['check']}: no file {pattern}")
                                print("   broke:", bad[-1])
                    if step["evidence"] and self.bardo:
                        self.still()
                        self.picture(f"{journey['id']}-{at + 1:02}-{'+'.join(one['check'] for one in step['evidence'])[:80]}")
            except (Stop, Cannot) as error:
                stopped = f"step {at + 1} ({steps[at]['do'] if steps else ''}): {error}"
                must = journey.get("must_stop")
                if isinstance(error, Cannot):
                    print(f"   left at {stopped}")
                elif must and must in str(error):
                    stopped = None
                else:
                    bad.append(f"{journey['id']} {stopped}")
                if self.bardo and self.bardo.poll() is None and not isinstance(error, Cannot):
                    print("   see", self.picture(f"{journey['id']}-stopped"))
                    self.tell(self.shots / f"{journey['id']}-stopped.txt")
            if self.options.tree and self.bardo and self.bardo.poll() is None:
                self.picture(f"{journey['id']}-end")
                self.tell(self.shots / f"{journey['id']}-end.txt")
            self.kill()
            print(f" {'STOPPED' if stopped else 'ok'} {journey['id']} ({time.time() - began:.0f} s, {len(steps)} steps) {stopped or ''}", flush=True)
        check = subprocess.run([self.program / "bardo-e2e", "cassettes", "check", self.cassettes], capture_output=True, text=True, cwd=REPOSITORY, env=self.env).stdout
        check = json.loads(check) if check.strip() else {"unmatched": [], "private": [], "never_played": [], "unreadable": "the recordings were not checked"}
        said = [f"requests unreadable: {check['unreadable']}"] if check.get("unreadable") else []
        said += [f"no recording for {one}" for one in check["unmatched"]] + [f"sent what no request may: {one}" for one in check["private"]]
        # Played whole only: a journey left out leaves its recordings unasked.
        if not self.options.only and not bad:
            conditions = [one for journey in self.run["journeys"] for step in journey["step"] for one in step["until"] + [e for kept in step["evidence"] for e in kept["expect"]]]
            silent = {one.get("asked") for one in conditions if one.get("times") == 0} | set(self.run["upkeep"])
            said += [f"nothing asked for the recording {one}" for one in check["never_played"] if one not in silent and not one.startswith("bardo-release")]
        for one in said:
            bad.append(one)
            print("  ", one)
        if self.cannot:
            print("   not checked here:", "; ".join(sorted(set(self.cannot))))
        return bad

    def tell(self, path):
        path.write_text("\n".join(node.line() for node in self.nodes()))


class Cannot(Exception):
    """A step only Windows has."""


def main():
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("files", nargs="+")
    options.add_argument("--look", help="only the looks whose name holds this (bancada, pt-BR, narrow); the first without it, `all` for each")
    options.add_argument("--only", action="append", help="only this journey (the ones before it are not played)")
    options.add_argument("--tree", action="store_true", help="keep the tree each journey ends on")
    options.add_argument("--steps", action="store_true", help="keep the tree and a picture of every step")
    options.add_argument("--keep-seeds", action="store_true", help="start from the seeds already made, though the program is newer")
    options.add_argument("--pass", dest="turn", default="0", help="the pass, which turns the looks over")
    options.add_argument("--work", type=Path, default=Path("/tmp/bardo-qa"))
    options.add_argument("--shots", type=Path)
    options.add_argument("--ffmpeg", type=Path, default=Path(os.environ.get("BARDO_FFMPEG_DIR", "/tmp/bardo-qa/ffmpeg/bin")))
    options = options.parse_args()
    options.shots = options.shots or options.work / "shots"
    # Paths in a database are whole: each screen has a place and seeds of its own.
    options.home = options.work / f"home{os.environ['DISPLAY'].strip(':')}"
    plan = options.home.with_suffix(".plan.json")
    made = subprocess.run([options.work / "program/bardo-e2e", "journeys", "plan", plan, options.turn, *options.files], cwd=REPOSITORY, capture_output=True, text=True)
    if made.returncode:
        sys.exit(made.stderr)
    runs = [run for shard in json.loads(plan.read_text())["shards"] for run in shard["runs"]]
    if options.look is None:
        seen = set()
        runs = [run for run in runs if run["about"] not in seen and not seen.add(run["about"])]
    elif options.look != "all":
        runs = [run for run in runs if options.look in run["look"]["name"]]
    options.files_window = FileWindow()
    bad = []
    for run in runs:
        print(run["name"], flush=True)
        player = Player(options, run)
        try:
            bad += player.play()
        except Stop as error:
            bad.append(str(error))
            print("  ", error)
        finally:
            player.kill()
    print("\n".join(["", "WRONG:", *bad]) if bad else "\nall held")
    sys.exit(bool(bad))


if __name__ == "__main__":
    main()
