"""A window with a text field that writes what is in it to a file: field.py file [seconds it takes for each key]"""
import sys, time, gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk
v = Gtk.TextView()
b = v.get_buffer()
b.connect("changed", lambda b: open(sys.argv[1], "w").write(b.get_text(b.get_start_iter(), b.get_end_iter(), True)))
# what reaches the window, for when something goes missing
log = open(sys.argv[1].replace(".txt", ".log"), "a")
def note(_, e, what):
    log.write(f"{time.time() % 1000:.3f} {what} {getattr(e, 'hardware_keycode', '')} {getattr(e, 'keyval', 0):x}\n"); log.flush()
v.connect("key-press-event", note, "key")
v.connect("focus-in-event", note, "focus in")
v.connect("focus-out-event", note, "focus out")
if len(sys.argv) > 2: v.connect("key-press-event", lambda *_: time.sleep(float(sys.argv[2])))
w = Gtk.Window(title="field")
w.set_default_size(500, 200)
w.add(v)
w.connect("destroy", Gtk.main_quit)
w.show_all()
w.move(20, 20)
Gtk.main()
