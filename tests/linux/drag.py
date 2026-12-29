"""A window from which a file can be dragged: drag.py file"""
import pathlib, sys, gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, Gtk
b = Gtk.Button(label="drag me")
b.drag_source_set(Gdk.ModifierType.BUTTON1_MASK, [], Gdk.DragAction.COPY)
b.drag_source_add_uri_targets()
b.connect("drag-data-get", lambda w, c, d, i, t: d.set_uris([pathlib.Path(sys.argv[1]).resolve().as_uri()]))
w = Gtk.Window(title="drag")
w.set_default_size(150, 100)
w.add(b)
w.show_all()
w.move(20, 500)
Gtk.main()
