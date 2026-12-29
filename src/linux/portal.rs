//! The desktop's services on D-Bus. On Wayland, only they can press keys in other programs or watch for a shortcut, and
//! the desktop asks the user first.
use super::ffi::*;
use super::{c, take};
use std::ffi::CStr;
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

const BUS: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const REMOTE: &str = "org.freedesktop.portal.RemoteDesktop";
const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";

/// An owned GVariant.
struct V(H);
unsafe impl Send for V {}
impl Drop for V { fn drop(&mut self) { if !self.0.is_null() { unsafe { g_variant_unref(self.0) } } } }
impl V {
    fn child(&self, i: usize) -> V { V(unsafe { g_variant_get_child_value(self.0, i) }) }
    fn get(&self, key: &str) -> Option<V> { let v = unsafe { g_variant_lookup_value(self.0, c(key).as_ptr(), null_mut()) }; (!v.is_null()).then_some(V(v)) }
    fn is(&self, ty: &str) -> bool { unsafe { CStr::from_ptr(g_variant_get_type_string(self.0)).to_bytes() == ty.as_bytes() } }
    fn text(&self) -> Option<String> { (self.is("s") || self.is("o")).then(|| unsafe { CStr::from_ptr(g_variant_get_string(self.0, null_mut())).to_string_lossy().into_owned() }) }
    fn number(&self) -> Option<u32> { self.is("u").then(|| unsafe { g_variant_get_uint32(self.0) }) }
}

/// A string as GVariant text, quoted.
fn quote(s: &str) -> String {
    unsafe {
        let v = V(g_variant_ref_sink(g_variant_new_string(c(s).as_ptr())));
        String::from_utf8(take(g_variant_print(v.0, 0)).unwrap_or_default()).unwrap_or_default()
    }
}

fn bus() -> Option<H> {
    unsafe {
        let b = g_bus_get_sync(2, null_mut(), null_mut()); // shared by the whole program
        if b.is_null() { return None }
        g_dbus_connection_set_exit_on_close(b, 0);
        Some(b)
    }
}

/// `args`: a tuple as GVariant text.
fn call(to: &str, path: &str, iface: &str, method: &str, args: &str) -> Option<V> {
    let b = bus()?;
    unsafe {
        let mut e = null_mut();
        let a = g_variant_parse(null_mut(), c(args).as_ptr(), null(), null_mut(), &mut e);
        if a.is_null() { report(method, e); return None }
        let r = g_dbus_connection_call_sync(b, c(to).as_ptr(), c(path).as_ptr(), c(iface).as_ptr(), c(method).as_ptr(), a, null_mut(), 0, 10_000, null_mut(), &mut e);
        g_variant_unref(a); // what is parsed is not floating
        if r.is_null() { report(method, e); return None }
        Some(V(r))
    }
}
unsafe fn report(method: &str, e: *mut GError) {
    if e.is_null() { return }
    unsafe {
        let s = CStr::from_ptr((*e).message).to_string_lossy();
        // many desktops do not have all of these: that is no error
        if !["ServiceUnknown", "UnknownMethod", "UnknownInterface"].iter().any(|k| s.contains(k)) { eprintln!("{method}: {s}") }
        g_error_free(e);
    }
}

type Heard = Box<dyn Fn(V) + Send>;
unsafe extern "C" fn heard(_: H, _: Str, _: Str, _: Str, _: Str, args: H, d: H) { unsafe { (*(d as *const Heard))(V(g_variant_ref_sink(args))) } }
unsafe extern "C" fn free(d: H) { drop(unsafe { Box::from_raw(d as *mut Heard) }) }
/// `f` runs in the thread's own main context, or the program's.
fn listen(iface: &str, member: &str, path: &str, f: impl Fn(V) + Send + 'static) -> Option<u32> {
    let d = Box::into_raw(Box::new(Box::new(f) as Heard));
    Some(unsafe { g_dbus_connection_signal_subscribe(bus()?, c(BUS).as_ptr(), c(iface).as_ptr(), c(member).as_ptr(), c(path).as_ptr(), null(), 0, heard, d.cast(), Some(free)) })
}

/// A portal request: calls, then waits for the answer, which may be the user's. `args` gets the option that names it.
fn request(iface: &str, method: &str, wait: Duration, args: impl Fn(&str) -> String) -> Option<V> {
    static N: AtomicU32 = AtomicU32::new(0);
    let token = format!("avatype{}_{}", std::process::id(), N.fetch_add(1, Relaxed));
    let sender = unsafe { CStr::from_ptr(g_dbus_connection_get_unique_name(bus()?)).to_string_lossy().trim_start_matches(':').replace('.', "_") };
    let (tx, rx) = std::sync::mpsc::channel();
    unsafe {
        let ctx = g_main_context_new();
        g_main_context_push_thread_default(ctx);
        let id = listen("org.freedesktop.portal.Request", "Response", &format!("{PATH}/request/{sender}/{token}"), move |v| { let _ = tx.send(v); });
        let mut answer = None;
        if call(BUS, PATH, iface, method, &args(&format!("'handle_token': <{}>", quote(&token)))).is_some() {
            let until = Instant::now() + wait;
            while answer.is_none() && Instant::now() < until {
                if g_main_context_iteration(ctx, 0) == 0 { std::thread::sleep(Duration::from_millis(20)) }
                answer = rx.try_recv().ok();
            }
        }
        if let (Some(b), Some(id)) = (bus(), id) { g_dbus_connection_signal_unsubscribe(b, id) }
        while g_main_context_iteration(ctx, 0) != 0 {}
        g_main_context_pop_thread_default(ctx);
        g_main_context_unref(ctx);
        let answer = answer?;
        (answer.child(0).number() == Some(0)).then(|| answer.child(1)) // 1: the user said no
    }
}

/// A new session of a portal.
fn session(iface: &str) -> Option<String> {
    // so that the desktop knows who asks; older ones do not have this
    static KNOWN: std::sync::Once = std::sync::Once::new();
    KNOWN.call_once(|| { call(BUS, PATH, "org.freedesktop.host.portal.Registry", "Register", &format!("({}, @a{{sv}} {{}})", quote(super::ID))); });
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Relaxed);
    let r = request(iface, "CreateSession", Duration::from_secs(20), |t| format!("({{{t}, 'session_handle_token': <'avatype{n}'>}},)"))?;
    r.get("session_handle")?.text()
}

/// The session that may press keys. The desktop remembers the user's yes by a token, which we keep.
static TYPING: Mutex<Option<String>> = Mutex::new(None);

/// Asks for permission to paste, once. At the start of the program, so that the question does not come between the user
/// and the text field.
pub fn prepare() -> bool {
    let Ok(mut typing) = TYPING.lock() else { return false };
    if typing.is_some() { return true }
    let file = crate::config::dir().join("portal.txt");
    let Some(s) = session(REMOTE) else { return false };
    let q = quote(&s);
    let token = std::fs::read_to_string(&file).ok().filter(|t| !t.trim().is_empty()).map_or(String::new(), |t| format!(", 'restore_token': <{}>", quote(t.trim())));
    // the keyboard only; remember until the user takes it back
    if request(REMOTE, "SelectDevices", Duration::from_secs(20), |t| format!("(objectpath {q}, {{{t}, 'types': <uint32 1>, 'persist_mode': <uint32 2>{token}}})")).is_none() { return false }
    let Some(r) = request(REMOTE, "Start", Duration::from_secs(180), |t| format!("(objectpath {q}, '', {{{t}}})")) else { return false };
    if let Some(t) = r.get("restore_token").and_then(|t| t.text()) {
        let _ = std::fs::create_dir_all(crate::config::dir());
        let _ = std::fs::write(&file, t);
    }
    *typing = Some(s);
    true
}

/// Presses Shift+Insert: it pastes in terminals too, where Ctrl+V does not.
pub fn paste() -> bool {
    for again in [true, false] {
        // no permission, or the desktop is still asking for it
        let Some(s) = TYPING.try_lock().ok().and_then(|t| t.clone()) else { return false };
        let key = |code: i32, down: u32| call(BUS, PATH, REMOTE, "NotifyKeyboardKeycode", &format!("(objectpath {}, @a{{sv}} {{}}, {code}, uint32 {down})", quote(&s))).is_some();
        let (shift, insert) = (42, 110);
        if key(shift, 1) {
            let ok = key(insert, 1) && key(insert, 0);
            key(shift, 0);
            std::thread::sleep(Duration::from_millis(150)); // it is read before the clipboard changes again
            return ok;
        }
        // the session has ended: once more
        if let Ok(mut t) = TYPING.lock() { *t = None }
        if !again || !prepare() { return false }
    }
    false
}

/// Asks the desktop to watch for the shortcut.
pub fn shortcut(trigger: &str) {
    static OPEN: Mutex<(Option<String>, u32)> = Mutex::new((None, 0));
    let Ok(mut open) = OPEN.lock() else { return };
    if let Some(old) = open.0.take() { call(BUS, &old, "org.freedesktop.portal.Session", "Close", "()"); }
    if let (Some(b), id @ 1..) = (bus(), open.1) { unsafe { g_dbus_connection_signal_unsubscribe(b, id) } }
    let Some(s) = session(SHORTCUTS) else { return };
    let name = quote(crate::lang::t!("شروع و پایان تایپ صوتی", "Start and stop dictation"));
    let mine = s.clone();
    open.1 = listen(SHORTCUTS, "Activated", PATH, move |v| if v.child(0).text().as_deref() == Some(&mine) { later(|| { super::app::app(|a| a.toggle()); }) }).unwrap_or(0);
    request(SHORTCUTS, "BindShortcuts", Duration::from_secs(180), |t| format!("(objectpath {}, [('toggle', {{'description': <{name}>, 'preferred_trigger': <{}>}})], '', {{{t}}})", quote(&s), quote(trigger)));
    open.0 = Some(s);
}

/// Whether the desktop is set to dark; None: it does not say.
pub fn dark() -> Option<bool> {
    let r = call(BUS, PATH, "org.freedesktop.portal.Settings", "Read", "('org.freedesktop.appearance', 'color-scheme')")?;
    let mut v = r.child(0);
    while v.is("v") { v = V(unsafe { g_variant_get_variant(v.0) }) }
    v.number().map(|n| n == 1)
}

/// A message beside the clock.
pub fn notify(title: &str, text: &str) {
    call("org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications", "Notify",
        &format!("('AvaType', uint32 0, {}, {}, {}, @as [], @a{{sv}} {{}}, -1)", quote(super::ID), quote(title), quote(text)));
}

/// Shows a file selected in its folder; false: the file manager cannot.
pub fn reveal(p: &std::path::Path) -> bool {
    let Some(uri) = (unsafe { take(g_filename_to_uri(super::c_path(p).as_ptr(), null(), null_mut())) }).and_then(|u| String::from_utf8(u).ok()) else { return false };
    call("org.freedesktop.FileManager1", "/org/freedesktop/FileManager1", "org.freedesktop.FileManager1", "ShowItems", &format!("([{}], '')", quote(&uri))).is_some()
}
