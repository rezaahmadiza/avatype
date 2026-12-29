//! The few declarations of GTK, GLib and X11 the program needs (no external crates), and closures as their callbacks.
#![allow(clashing_extern_declarations)]
pub use super::win::H;
use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong};
use std::ptr::null_mut;

pub type Str = *const c_char;
#[repr(C)] #[derive(Clone, Copy, Default, Debug)] pub struct Rect { pub x: c_int, pub y: c_int, pub w: c_int, pub h: c_int }
#[repr(C)] pub struct GError { domain: u32, code: c_int, pub message: *mut c_char }
#[repr(C)] pub struct GList { pub data: H, pub next: *mut GList, prev: *mut GList }
#[repr(C)] pub struct GSList { pub data: H, pub next: *mut GSList }

#[link(name = "gtk-3")]
unsafe extern "C" {
    pub fn gtk_init_check(argc: H, argv: H) -> c_int;
    pub fn gtk_main();
    pub fn gtk_widget_set_default_direction(d: c_int);
    pub fn gtk_window_new(ty: c_int) -> H;
    pub fn gtk_window_set_title(w: H, t: Str);
    pub fn gtk_window_set_default_size(w: H, x: c_int, y: c_int);
    pub fn gtk_window_set_resizable(w: H, on: c_int);
    pub fn gtk_window_set_keep_above(w: H, on: c_int);
    pub fn gtk_window_set_position(w: H, p: c_int);
    pub fn gtk_window_set_type_hint(w: H, t: c_int);
    pub fn gtk_window_set_accept_focus(w: H, on: c_int);
    pub fn gtk_window_set_default_icon_from_file(f: Str, e: H) -> c_int;
    pub fn gtk_window_move(w: H, x: c_int, y: c_int);
    pub fn gtk_window_resize(w: H, x: c_int, y: c_int);
    pub fn gtk_window_present_with_time(w: H, t: u32);
    pub fn gtk_widget_realize(w: H);
    pub fn gtk_window_get_focus(w: H) -> H;
    pub fn gtk_widget_show_all(w: H);
    pub fn gtk_widget_show(w: H);
    pub fn gtk_widget_hide(w: H);
    pub fn gtk_widget_get_visible(w: H) -> c_int;
    pub fn gtk_widget_destroy(w: H);
    pub fn gtk_widget_set_app_paintable(w: H, on: c_int);
    pub fn gtk_widget_set_visual(w: H, v: H);
    pub fn gtk_widget_get_screen(w: H) -> H;
    pub fn gtk_widget_get_window(w: H) -> H;
    pub fn gtk_widget_get_scale_factor(w: H) -> c_int;
    pub fn gtk_widget_set_size_request(w: H, x: c_int, y: c_int);
    pub fn gtk_widget_add_events(w: H, e: c_int);
    pub fn gtk_widget_queue_draw(w: H);
    pub fn gtk_widget_shape_combine_region(w: H, r: H);
    pub fn gtk_widget_input_shape_combine_region(w: H, r: H);
    pub fn gtk_widget_get_preferred_size(w: H, min: *mut [c_int; 2], natural: *mut [c_int; 2]);
    pub fn gtk_widget_get_style_context(w: H) -> H;
    pub fn gtk_widget_set_sensitive(w: H, on: c_int);
    pub fn gtk_widget_set_halign(w: H, a: c_int);
    pub fn gtk_widget_set_valign(w: H, a: c_int);
    pub fn gtk_widget_set_name(w: H, n: Str);
    pub fn gtk_widget_get_name(w: H) -> Str;
    pub fn gtk_widget_grab_focus(w: H);
    pub fn gtk_style_context_add_class(c: H, n: Str);
    pub fn gtk_style_context_add_provider_for_screen(s: H, p: H, prio: c_uint);
    pub fn gtk_css_provider_new() -> H;
    pub fn gtk_css_provider_load_from_data(p: H, d: Str, n: isize, e: *mut *mut GError) -> c_int;
    pub fn gtk_box_new(o: c_int, spacing: c_int) -> H;
    pub fn gtk_box_pack_start(b: H, w: H, expand: c_int, fill: c_int, pad: c_uint);
    pub fn gtk_box_pack_end(b: H, w: H, expand: c_int, fill: c_int, pad: c_uint);
    pub fn gtk_box_reorder_child(b: H, w: H, at: c_int);
    pub fn gtk_container_add(b: H, w: H);
    pub fn gtk_container_get_children(b: H) -> *mut GList;
    pub fn gtk_box_get_type() -> usize;
    pub fn gtk_label_new(s: Str) -> H;
    pub fn gtk_label_set_text(l: H, s: Str);
    pub fn gtk_label_set_markup(l: H, s: Str);
    pub fn gtk_label_set_line_wrap(l: H, on: c_int);
    pub fn gtk_label_set_line_wrap_mode(l: H, m: c_int);
    pub fn gtk_label_set_max_width_chars(l: H, n: c_int);
    pub fn gtk_label_set_ellipsize(l: H, m: c_int);
    pub fn gtk_label_set_xalign(l: H, x: f32);
    pub fn gtk_image_new_from_icon_name(n: Str, size: c_int) -> H;
    pub fn gtk_image_new_from_surface(s: H) -> H;
    pub fn gtk_image_set_pixel_size(i: H, n: c_int);
    pub fn gtk_icon_theme_get_default() -> H;
    pub fn gtk_icon_theme_has_icon(t: H, n: Str) -> c_int;
    pub fn gtk_button_new() -> H;
    pub fn gtk_button_new_with_label(s: Str) -> H;
    pub fn gtk_switch_new() -> H;
    pub fn gtk_switch_set_active(b: H, on: c_int);
    pub fn gtk_switch_get_active(b: H) -> c_int;
    pub fn gtk_progress_bar_new() -> H;
    pub fn gtk_progress_bar_set_fraction(b: H, f: f64);
    pub fn gtk_scrolled_window_new(h: H, v: H) -> H;
    pub fn gtk_scrolled_window_set_policy(s: H, h: c_int, v: c_int);
    pub fn gtk_menu_new() -> H;
    pub fn gtk_menu_item_new_with_label(s: Str) -> H;
    pub fn gtk_check_menu_item_new_with_label(s: Str) -> H;
    pub fn gtk_check_menu_item_set_active(i: H, on: c_int);
    pub fn gtk_separator_menu_item_new() -> H;
    pub fn gtk_menu_item_set_submenu(i: H, m: H);
    pub fn gtk_menu_shell_append(m: H, i: H);
    pub fn gtk_menu_popup_at_pointer(m: H, e: H);
    pub fn gtk_menu_popup_at_widget(m: H, w: H, wa: c_int, ma: c_int, e: H);
    pub fn gtk_file_chooser_native_new(t: Str, parent: H, action: c_int, ok: Str, cancel: Str) -> H;
    pub fn gtk_file_chooser_set_select_multiple(c: H, on: c_int);
    pub fn gtk_file_chooser_add_filter(c: H, f: H);
    pub fn gtk_file_chooser_get_filenames(c: H) -> *mut GSList;
    pub fn gtk_file_filter_new() -> H;
    pub fn gtk_file_filter_set_name(f: H, n: Str);
    pub fn gtk_file_filter_add_mime_type(f: H, n: Str);
    pub fn gtk_file_filter_add_pattern(f: H, n: Str);
    pub fn gtk_native_dialog_run(d: H) -> c_int;
    pub fn gtk_clipboard_get(a: H) -> H;
    pub fn gtk_clipboard_set_text(c: H, s: Str, n: c_int);
    pub fn gtk_drag_dest_set(w: H, flags: c_int, t: H, n: c_int, actions: c_int);
    pub fn gtk_drag_dest_add_uri_targets(w: H);
    pub fn gtk_selection_data_get_uris(d: H) -> *mut *mut c_char;
    pub fn gtk_status_icon_new_from_file(f: Str) -> H;
    pub fn gtk_status_icon_set_tooltip_text(i: H, t: Str);
    pub fn gtk_settings_get_default() -> H;
}
#[link(name = "gdk-3")]
unsafe extern "C" {
    pub fn gdk_set_allowed_backends(s: Str);
    pub fn gdk_set_program_class(s: Str);
    pub fn gdk_display_get_default() -> H;
    pub fn gdk_display_get_monitor_at_point(d: H, x: c_int, y: c_int) -> H;
    pub fn gdk_display_get_primary_monitor(d: H) -> H;
    pub fn gdk_display_get_monitor(d: H, n: c_int) -> H;
    pub fn gdk_monitor_get_workarea(m: H, r: *mut Rect);
    pub fn gdk_screen_get_default() -> H;
    pub fn gdk_screen_get_rgba_visual(s: H) -> H;
    pub fn gdk_screen_is_composited(s: H) -> c_int;
    pub fn gdk_window_raise(w: H);
    pub fn gdk_x11_get_server_time(w: H) -> u32;
    pub fn gdk_event_get_root_coords(e: H, x: *mut f64, y: *mut f64) -> c_int;
    pub fn gdk_event_get_button(e: H, b: *mut c_uint) -> c_int;
    pub fn gdk_event_get_keyval(e: H, k: *mut c_uint) -> c_int;
    pub fn gdk_atom_intern(s: Str, only: c_int) -> H;
}
#[link(name = "cairo")]
unsafe extern "C" {
    pub fn cairo_image_surface_create_for_data(d: *mut u8, f: c_int, w: c_int, h: c_int, stride: c_int) -> H;
    pub fn cairo_image_surface_create(f: c_int, w: c_int, h: c_int) -> H;
    pub fn cairo_image_surface_get_data(s: H) -> *mut u32;
    pub fn cairo_surface_mark_dirty(s: H);
    pub fn cairo_surface_flush(s: H);
    pub fn cairo_surface_set_device_scale(s: H, x: f64, y: f64);
    pub fn cairo_surface_write_to_png(s: H, f: Str) -> c_int;
    pub fn cairo_surface_destroy(s: H);
    pub fn cairo_set_source_surface(c: H, s: H, x: f64, y: f64);
    pub fn cairo_set_operator(c: H, o: c_int);
    pub fn cairo_paint(c: H);
    pub fn cairo_region_create() -> H;
    pub fn cairo_region_union_rectangle(g: H, r: *const Rect) -> c_int;
    pub fn cairo_region_destroy(r: H);
}
#[link(name = "fontconfig")]
unsafe extern "C" { pub fn FcConfigAppFontAddFile(c: H, f: Str) -> c_int; }
#[link(name = "gobject-2.0")]
unsafe extern "C" {
    pub fn g_signal_connect_data(o: H, s: Str, f: H, data: H, free: Option<unsafe extern "C" fn(H, H)>, flags: c_int) -> c_ulong;
    pub fn g_type_check_instance_is_a(o: H, ty: usize) -> c_int;
    pub fn g_object_unref(o: H);
    pub fn g_object_set(o: H, name: Str, ...);
    pub fn g_object_get(o: H, name: Str, ...);
}
#[link(name = "glib-2.0")]
unsafe extern "C" {
    pub fn g_free(p: H);
    pub fn g_strfreev(p: H);
    pub fn g_error_free(e: *mut GError);
    pub fn g_list_free(l: *mut GList);
    pub fn g_slist_free(l: *mut GSList);
    pub fn g_set_prgname(s: Str);
    pub fn g_set_application_name(s: Str);
    pub fn g_filename_from_uri(u: Str, host: H, e: H) -> *mut c_char;
    pub fn g_filename_to_uri(f: Str, host: Str, e: H) -> *mut c_char;
    pub fn g_markup_escape_text(s: Str, n: isize) -> *mut c_char;
    pub fn g_compute_checksum_for_data(ty: c_int, d: *const u8, n: usize) -> *mut c_char;
    pub fn g_idle_add_full(prio: c_int, f: unsafe extern "C" fn(H) -> c_int, d: H, free: Option<unsafe extern "C" fn(H)>) -> c_uint;
    pub fn g_timeout_add_full(prio: c_int, ms: c_uint, f: unsafe extern "C" fn(H) -> c_int, d: H, free: Option<unsafe extern "C" fn(H)>) -> c_uint;
    pub fn g_main_loop_new(c: H, run: c_int) -> H;
    pub fn g_main_loop_run(l: H);
    pub fn g_main_loop_quit(l: H);
    pub fn g_main_loop_unref(l: H);
    pub fn g_main_context_new() -> H;
    pub fn g_main_context_unref(c: H);
    pub fn g_main_context_iteration(c: H, block: c_int) -> c_int;
    pub fn g_main_context_push_thread_default(c: H);
    pub fn g_main_context_pop_thread_default(c: H);
    pub fn g_variant_parse(ty: H, s: Str, end: Str, e: H, err: *mut *mut GError) -> H;
    pub fn g_variant_new_string(s: Str) -> H;
    pub fn g_variant_print(v: H, types: c_int) -> *mut c_char;
    pub fn g_variant_ref_sink(v: H) -> H;
    pub fn g_variant_unref(v: H);
    pub fn g_variant_get_child_value(v: H, i: usize) -> H;
    pub fn g_variant_lookup_value(v: H, k: Str, ty: H) -> H;
    pub fn g_variant_get_variant(v: H) -> H;
    pub fn g_variant_get_string(v: H, n: H) -> Str;
    pub fn g_variant_get_uint32(v: H) -> u32;
    pub fn g_variant_get_type_string(v: H) -> Str;
}
#[link(name = "glib-2.0")]
unsafe extern "C" { pub fn g_unix_fd_add_full(prio: c_int, fd: c_int, cond: c_int, f: unsafe extern "C" fn(c_int, c_int, H) -> c_int, d: H, free: Option<unsafe extern "C" fn(H)>) -> c_uint; }
#[link(name = "gio-2.0")]
unsafe extern "C" {
    pub fn g_bus_get_sync(ty: c_int, cancel: H, e: H) -> H;
    pub fn g_dbus_connection_get_unique_name(c: H) -> Str;
    pub fn g_dbus_connection_set_exit_on_close(c: H, on: c_int);
    pub fn g_dbus_connection_call_sync(c: H, bus: Str, path: Str, iface: Str, method: Str, args: H, reply: H, flags: c_int, ms: c_int, cancel: H, e: *mut *mut GError) -> H;
    pub fn g_dbus_connection_signal_subscribe(c: H, sender: Str, iface: Str, member: Str, path: Str, arg0: Str, flags: c_int,
        f: unsafe extern "C" fn(H, Str, Str, Str, Str, H, H), d: H, free: Option<unsafe extern "C" fn(H)>) -> c_uint;
    pub fn g_dbus_connection_signal_unsubscribe(c: H, id: c_uint);
}

#[repr(C)] pub struct XKeyEvent {
    pub ty: c_int, pub serial: c_ulong, pub sent: c_int, pub display: H, pub window: c_ulong, pub root: c_ulong, pub sub: c_ulong, pub time: c_ulong,
    pub x: c_int, pub y: c_int, pub xr: c_int, pub yr: c_int, pub state: c_uint, pub keycode: c_uint, pub same: c_int,
}
#[repr(C)] #[derive(Clone, Copy)] pub struct XClientMessageEvent {
    pub ty: c_int, pub serial: c_ulong, pub send_event: c_int, pub display: H, pub window: c_ulong, pub message: c_ulong, pub format: c_int, pub data: [c_long; 5],
}
#[repr(C)] pub union XEvent { pub ty: c_int, pub client: XClientMessageEvent, pub key: std::mem::ManuallyDrop<XKeyEvent>, pad: [c_long; 24] }
#[link(name = "X11")]
unsafe extern "C" {
    pub fn XOpenDisplay(n: Str) -> H;
    pub fn XCloseDisplay(d: H) -> c_int;
    pub fn XDefaultRootWindow(d: H) -> c_ulong;
    pub fn XConnectionNumber(d: H) -> c_int;
    pub fn XSetErrorHandler(f: Option<unsafe extern "C" fn(H, H) -> c_int>) -> H;
    pub fn XSync(d: H, discard: c_int) -> c_int;
    pub fn XFlush(d: H) -> c_int;
    pub fn XFree(p: H) -> c_int;
    pub fn XGetInputFocus(d: H, w: *mut c_ulong, revert: *mut c_int) -> c_int;
    pub fn XQueryTree(d: H, w: c_ulong, root: *mut c_ulong, parent: *mut c_ulong, children: *mut *mut c_ulong, n: *mut c_uint) -> c_int;
    pub fn XInternAtom(d: H, n: Str, exists: c_int) -> c_ulong;
    pub fn XSelectInput(d: H, w: c_ulong, mask: c_long) -> c_int;
    pub fn XSendEvent(d: H, w: c_ulong, up: c_int, mask: c_long, e: *mut XEvent) -> c_int;
    pub fn XGetWindowProperty(d: H, w: c_ulong, name: c_ulong, from: c_long, n: c_long, delete: c_int, ty: c_ulong, got: *mut c_ulong, format: *mut c_int, count: *mut c_ulong, left: *mut c_ulong, p: *mut H) -> c_int;
    pub fn XPending(d: H) -> c_int;
    pub fn XNextEvent(d: H, e: *mut XEvent) -> c_int;
    pub fn XKeysymToKeycode(d: H, k: c_ulong) -> u8;
    pub fn XDisplayKeycodes(d: H, min: *mut c_int, max: *mut c_int) -> c_int;
    pub fn XGetKeyboardMapping(d: H, first: u8, n: c_int, per: *mut c_int) -> *mut c_ulong;
    pub fn XChangeKeyboardMapping(d: H, first: c_int, per: c_int, syms: *const c_ulong, n: c_int) -> c_int;
    pub fn XRefreshKeyboardMapping(e: *mut XEvent) -> c_int;
    pub fn XGrabKey(d: H, code: c_int, mods: c_uint, w: c_ulong, owner: c_int, pm: c_int, km: c_int) -> c_int;
    pub fn XUngrabKey(d: H, code: c_int, mods: c_uint, w: c_ulong) -> c_int;
    pub fn XQueryPointer(d: H, w: c_ulong, r: *mut c_ulong, ch: *mut c_ulong, rx: *mut c_int, ry: *mut c_int, x: *mut c_int, y: *mut c_int, mask: *mut c_uint) -> c_int;
    pub fn XkbSetDetectableAutoRepeat(d: H, on: c_int, ok: *mut c_int) -> c_int;
}
#[link(name = "Xtst")]
unsafe extern "C" { pub fn XTestFakeKeyEvent(d: H, code: c_uint, down: c_int, delay: c_ulong) -> c_int; }
unsafe extern "C" {
    pub fn dlopen(n: Str, flags: c_int) -> H;
    pub fn dlsym(l: H, n: Str) -> H;
}

/// The first of these libraries that is installed.
pub fn library(names: &[&str]) -> Option<H> { names.iter().map(|n| unsafe { dlopen(super::c(n).as_ptr(), 2 | 0x100) }).find(|l| !l.is_null()) }
/// `func!(library, "name", fn(args) -> result)`: None if the library lacks it.
macro_rules! func { ($lib:expr, $name:literal, fn($($t:ty),*) $(-> $r:ty)?) => {{
    let p = unsafe { $crate::linux::ffi::dlsym($lib, concat!($name, "\0").as_ptr().cast()) };
    if p.is_null() { None } else { Some(unsafe { std::mem::transmute::<$crate::linux::win::H, unsafe extern "C" fn($($t),*) $(-> $r)?>(p) }) }
}}; }
pub(crate) use func;

type Plain = Box<dyn Fn()>;
type Event = Box<dyn Fn(H) -> bool>;
unsafe extern "C" fn plain(_: H, d: H) { unsafe { (*(d as *const Plain))() } }
unsafe extern "C" fn event(_: H, e: H, d: H) -> c_int { unsafe { (*(d as *const Event))(e) as c_int } }
unsafe extern "C" fn free_plain(d: H, _: H) { drop(unsafe { Box::from_raw(d as *mut Plain) }) }
unsafe extern "C" fn free_event(d: H, _: H) { drop(unsafe { Box::from_raw(d as *mut Event) }) }

/// A signal without arguments, such as "clicked".
pub fn on(o: H, signal: &str, f: impl Fn() + 'static) {
    let d = Box::into_raw(Box::new(Box::new(f) as Plain));
    unsafe { g_signal_connect_data(o, super::c(signal).as_ptr(), plain as *const () as H, d.cast(), Some(free_plain), 0) };
}
/// A signal with one argument: an event, or what to draw on. The closure's true: it is dealt with.
pub fn on_event(o: H, signal: &str, f: impl Fn(H) -> bool + 'static) {
    let d = Box::into_raw(Box::new(Box::new(f) as Event));
    unsafe { g_signal_connect_data(o, super::c(signal).as_ptr(), event as *const () as H, d.cast(), Some(free_event), 0) };
}

/// Runs `f` on the main thread, after what is already waiting there. From any thread.
pub fn later(f: impl FnOnce() + Send + 'static) {
    type Once = Box<dyn FnOnce()>;
    unsafe extern "C" fn run(d: H) -> c_int { unsafe { Box::from_raw(d as *mut Once)() }; 0 }
    let d = Box::into_raw(Box::new(Box::new(f) as Once));
    unsafe { g_idle_add_full(0, run, d.cast(), None) };
}
/// Runs `f` on the main thread every `ms`, until it returns false.
pub fn every(ms: u32, f: impl FnMut() -> bool + 'static) {
    type Again = Box<dyn FnMut() -> bool>;
    unsafe extern "C" fn run(d: H) -> c_int { unsafe { (*(d as *mut Again))() as c_int } }
    unsafe extern "C" fn free(d: H) { drop(unsafe { Box::from_raw(d as *mut Again) }) }
    let d = Box::into_raw(Box::new(Box::new(f) as Again));
    unsafe { g_timeout_add_full(0, ms, run, d.cast(), Some(free)) };
}

/// Brings a window to the front with the keyboard in it. The time tells the window manager that the user asked for it.
pub fn present(w: H) {
    unsafe {
        gtk_widget_add_events(w, 0x10000); // changes of properties: that is how the time is asked for
        gtk_widget_realize(w);
        gtk_window_present_with_time(w, gdk_x11_get_server_time(gtk_widget_get_window(w)));
    }
}

pub fn class(w: H, names: &[&str]) { for n in names { unsafe { gtk_style_context_add_class(gtk_widget_get_style_context(w), super::c(n).as_ptr()) } } }

/// The program's button at any size, sharp on this screen.
pub fn picture(look: crate::draw::Look, size: i32, scale: i32, t: f32, level: f32) -> H {
    unsafe {
        let n = size * scale;
        let s = cairo_image_surface_create(0, n, n);
        cairo_surface_flush(s);
        let p = cairo_image_surface_get_data(s);
        // rows of 4-byte pixels need no padding
        if !p.is_null() { crate::draw::render(std::slice::from_raw_parts_mut(p, (n * n) as usize), n as usize, look, t, level) }
        cairo_surface_mark_dirty(s);
        cairo_surface_set_device_scale(s, scale as f64, scale as f64);
        s
    }
}

/// The file names in what was dropped.
pub fn dropped(data: H) -> Vec<std::path::PathBuf> {
    unsafe {
        let uris = gtk_selection_data_get_uris(data);
        if uris.is_null() { return Vec::new() }
        let files = (0..).map(|i| *uris.add(i)).take_while(|u| !u.is_null())
            .filter_map(|u| super::take_path(g_filename_from_uri(u, null_mut(), null_mut()))).filter(|p| p.is_file()).collect();
        g_strfreev(uris.cast());
        files
    }
}
/// Makes a window take dropped files and convert them.
pub fn takes_files(w: H) {
    type Drop = unsafe extern "C" fn(H, H, c_int, c_int, H, c_uint, c_uint, H);
    unsafe extern "C" fn received(_: H, _: H, _: c_int, _: c_int, data: H, _: c_uint, _: c_uint, _: H) {
        let files = dropped(data);
        super::app::app(|a| a.convert(files));
    }
    unsafe {
        gtk_drag_dest_set(w, 7, null_mut(), 0, 2); // all the usual handling; copy
        gtk_drag_dest_add_uri_targets(w);
        g_signal_connect_data(w, c"drag-data-received".as_ptr(), received as Drop as *const () as H, null_mut(), None, 0);
    }
}
