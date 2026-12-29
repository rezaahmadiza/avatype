"""Stands in for the portal of GNOME or KDE: says yes, writes the keys it is asked to press to a file, and "presses" the
shortcut when it gets SIGUSR1: portal.py file"""
import signal, sys, dbus, dbus.service, dbus.mainloop.glib
from gi.repository import GLib
dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
RD, GS, RQ = "org.freedesktop.portal.RemoteDesktop", "org.freedesktop.portal.GlobalShortcuts", "org.freedesktop.portal.Request"
shortcuts = []
def log(*a): print(*a, file=open(sys.argv[1], "a"))
class Request(dbus.service.Object):
    @dbus.service.signal(RQ, signature="ua{sv}")
    def Response(self, code, results): pass
class Portal(dbus.service.Object):
    def answer(self, sender, options, results):
        path = "/org/freedesktop/portal/desktop/request/%s/%s" % (sender[1:].replace(".", "_"), options["handle_token"])
        r = Request(bus, path)
        GLib.timeout_add(100, lambda: r.Response(0, results))
        return dbus.ObjectPath(path)
    def create(self, sender, o): return "/org/freedesktop/portal/desktop/session/%s/%s" % (sender[1:].replace(".", "_"), o["session_handle_token"])
    @dbus.service.method(RD, in_signature="a{sv}", out_signature="o", sender_keyword="s")
    def CreateSession(self, o, s): log("remote session"); return self.answer(s, o, {"session_handle": self.create(s, o)})
    @dbus.service.method(RD, in_signature="oa{sv}", out_signature="o", sender_keyword="s")
    def SelectDevices(self, h, o, s): log("devices", int(o["types"]), "persist", int(o["persist_mode"]), "token", o.get("restore_token", "-")); return self.answer(s, o, {})
    @dbus.service.method(RD, in_signature="osa{sv}", out_signature="o", sender_keyword="s")
    def Start(self, h, w, o, s): log("start"); return self.answer(s, o, {"devices": dbus.UInt32(1), "restore_token": "secret-1"})
    @dbus.service.method(RD, in_signature="oa{sv}iu", out_signature="")
    def NotifyKeyboardKeycode(self, h, o, code, state): log("key", int(code), int(state))
class Shortcuts(Portal):
    @dbus.service.method(GS, in_signature="a{sv}", out_signature="o", sender_keyword="s")
    def CreateSession(self, o, s): return self.answer(s, o, {"session_handle": self.create(s, o)})
    @dbus.service.method(GS, in_signature="oa(sa{sv})sa{sv}", out_signature="o", sender_keyword="s")
    def BindShortcuts(self, h, l, w, o, s): shortcuts[:] = [h]; log("shortcut", l[0][0], l[0][1]["preferred_trigger"]); return self.answer(s, o, {})
    @dbus.service.signal(GS, signature="osta{sv}")
    def Activated(self, h, i, t, o): pass
name = dbus.service.BusName("org.freedesktop.portal.Desktop", bus)
# one object with both interfaces: python-dbus finds methods by interface along the classes
p = Shortcuts(bus, "/org/freedesktop/portal/desktop")
GLib.unix_signal_add(GLib.PRIORITY_DEFAULT, signal.SIGUSR1, lambda: p.Activated(shortcuts[0], "toggle", 0, {}) or True)
GLib.MainLoop().run()
