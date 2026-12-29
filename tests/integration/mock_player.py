#!/usr/bin/python3
"""A stand-in MPRIS player that behaves the way ZBQ does.

Like ZBQ it reports Shuffle, LoopStatus and Volume as constants, hands out a new
track id each time it publishes metadata, and with --lag reports that it was
paused or resumed only after a while. It streams, and so has links and drops
seeks without a word, unless --local makes it play local files. Control it over
the bus through the org.omarchyqobuz.Mock interface on the same object.
"""

import argparse
import time

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

PATH = "/org/mpris/MediaPlayer2"
ROOT = "org.mpris.MediaPlayer2"
PLAYER = "org.mpris.MediaPlayer2.Player"
MOCK = "org.omarchyqobuz.Mock"
PROPERTIES = "org.freedesktop.DBus.Properties"

TRACKS = [
    ("So What", ["Miles Davis"], "Kind of Blue", 545),
    ("Blue in Green", ["Miles Davis", "Bill Evans"], "Kind of Blue", 337),
    ("A Title So Long That No Bar Anywhere Could Hold It Without Cutting It Short", ["Ett band med åäö & <b>markup</b>"], "$(touch /tmp/pwned)", 61),
]


class MockPlayer(dbus.service.Object):
    def __init__(self, bus, identity, desktop_entry, art, length, lag, local):
        super().__init__(bus, PATH)
        self.identity = identity
        self.desktop_entry = desktop_entry
        self.art = art
        self.fixed_length = length
        self.lag = lag
        self.local = local
        self.index = 0
        self.sequence = 0
        self.status = "Stopped"
        self.published_status = "Stopped"
        self.offset = 0.0
        self.since = time.monotonic()
        self.calls = []

    def length(self):
        return self.fixed_length or TRACKS[self.index][3]

    def position(self):
        running = time.monotonic() - self.since if self.status == "Playing" else 0
        return min(self.offset + running, self.length())

    def metadata(self):
        if self.status == "Stopped":
            return dbus.Dictionary({}, signature="sv")
        title, artists, album, _ = TRACKS[self.index]
        data = {
            "mpris:trackid": dbus.ObjectPath(f"/com/blitzfc/qbz/track/{self.sequence}"),
            "mpris:length": dbus.Int64(self.length() * 1_000_000),
            "xesam:title": title,
            "xesam:artist": dbus.Array(artists, signature="s"),
            "xesam:album": album,
        }
        if not self.local:
            data["xesam:url"] = f"https://open.qobuz.com/track/{self.index + 1}"
        if self.art:
            data["mpris:artUrl"] = self.art[self.index % len(self.art)]
        return dbus.Dictionary(data, signature="sv")

    def player_properties(self):
        return {
            "PlaybackStatus": self.published_status,
            "LoopStatus": "None",
            "Shuffle": False,
            "Rate": 1.0,
            "MinimumRate": 1.0,
            "MaximumRate": 1.0,
            "Volume": 1.0,
            "Metadata": self.metadata(),
            "Position": dbus.Int64(int(self.position() * 1_000_000)),
            "CanGoNext": True,
            "CanGoPrevious": True,
            "CanPlay": True,
            "CanPause": True,
            "CanSeek": True,
            "CanControl": True,
        }

    def publish(self, *names):
        properties = self.player_properties()
        self.PropertiesChanged(PLAYER, {name: properties[name] for name in names}, [])

    def set_status(self, status):
        self.offset = 0.0 if status == "Stopped" else self.position()
        self.since = time.monotonic()
        self.status = status
        GLib.timeout_add(self.lag, self.publish_status)

    def publish_status(self):
        self.published_status = self.status
        self.publish("PlaybackStatus", "Metadata")
        return GLib.SOURCE_REMOVE

    def change_track(self, step):
        self.index = (self.index + step) % len(TRACKS)
        self.sequence += 1
        self.offset = 0.0
        self.since = time.monotonic()
        self.publish("Metadata")

    def move_to(self, seconds):
        self.offset = max(0.0, min(seconds, self.length()))
        self.since = time.monotonic()

    def seek_to(self, seconds):
        if not self.local:
            return
        self.move_to(seconds)
        self.Seeked(dbus.Int64(int(self.offset * 1_000_000)))

    @dbus.service.method(PROPERTIES, in_signature="ss", out_signature="v")
    def Get(self, interface, name):
        return self.GetAll(interface)[name]

    @dbus.service.method(PROPERTIES, in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        if interface == PLAYER:
            return self.player_properties()
        return {
            "CanQuit": True,
            "CanRaise": True,
            "HasTrackList": False,
            "Identity": self.identity,
            "DesktopEntry": self.desktop_entry,
            "SupportedUriSchemes": dbus.Array([], signature="s"),
            "SupportedMimeTypes": dbus.Array([], signature="s"),
        }

    @dbus.service.method(PROPERTIES, in_signature="ssv")
    def Set(self, _interface, name, _value):
        self.calls.append(f"Set{name}")

    @dbus.service.signal(PROPERTIES, signature="sa{sv}as")
    def PropertiesChanged(self, interface, changed, invalidated):
        pass

    @dbus.service.signal(PLAYER, signature="x")
    def Seeked(self, position):
        pass

    @dbus.service.method(ROOT)
    def Raise(self):
        self.calls.append("Raise")

    @dbus.service.method(ROOT)
    def Quit(self):
        loop.quit()

    @dbus.service.method(PLAYER)
    def Play(self):
        self.calls.append("Play")
        self.set_status("Playing")

    @dbus.service.method(PLAYER)
    def Pause(self):
        self.calls.append("Pause")
        self.set_status("Paused")

    @dbus.service.method(PLAYER)
    def PlayPause(self):
        self.calls.append("PlayPause")
        self.set_status("Paused" if self.status == "Playing" else "Playing")

    @dbus.service.method(PLAYER)
    def Stop(self):
        self.calls.append("Stop")
        self.set_status("Stopped")

    @dbus.service.method(PLAYER)
    def Next(self):
        self.calls.append("Next")
        self.change_track(1)

    @dbus.service.method(PLAYER)
    def Previous(self):
        self.calls.append("Previous")
        self.change_track(-1)

    @dbus.service.method(PLAYER, in_signature="x")
    def Seek(self, offset):
        self.calls.append("Seek")
        self.seek_to(self.position() + offset / 1_000_000)

    @dbus.service.method(PLAYER, in_signature="ox")
    def SetPosition(self, _track, position):
        self.calls.append("SetPosition")
        self.seek_to(position / 1_000_000)

    @dbus.service.method(MOCK, out_signature="s")
    def Calls(self):
        return " ".join(self.calls)

    @dbus.service.method(MOCK, in_signature="u")
    def Jump(self, seconds):
        """What a seek in ZBQ's own window does to a stream: no signal."""
        self.move_to(seconds)

    @dbus.service.method(MOCK)
    def Republish(self):
        """What ZBQ does when a cover arrives: same track, new track id."""
        self.sequence += 1
        self.publish("Metadata")


def parse_arguments():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bus", default="lol.zbq.ZBQ")
    parser.add_argument("--identity", default="ZBQ")
    parser.add_argument("--desktop-entry", default="lol.zbq.ZBQ")
    parser.add_argument("--art", action="append", default=[], help="a cover URL; repeat for one per track")
    parser.add_argument("--length", type=int, help="seconds, for every track")
    parser.add_argument("--lag", type=int, default=0, help="milliseconds")
    parser.add_argument("--local", action="store_true", help="play local files instead of streaming")
    parser.add_argument("--status", default="Stopped", choices=["Playing", "Paused", "Stopped"])
    return parser.parse_args()


if __name__ == "__main__":
    arguments = parse_arguments()
    dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
    session = dbus.SessionBus()
    player = MockPlayer(session, arguments.identity, arguments.desktop_entry, arguments.art, arguments.length, arguments.lag, arguments.local)
    player.status = player.published_status = arguments.status
    name = dbus.service.BusName(f"{ROOT}.{arguments.bus}", session, do_not_queue=True)
    loop = GLib.MainLoop()
    loop.run()
