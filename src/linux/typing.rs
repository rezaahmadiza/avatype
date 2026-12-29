//! Types text into the focused window. On X11 as key presses: each letter gets a key of its own from the unused ones of
//! the keyboard, so any layout works and the clipboard is untouched. On Wayland, where programs cannot press keys by
//! themselves: `wtype` where the desktop allows it, else the clipboard and a paste through the desktop's portal.
use super::ffi::*;
use super::{has, portal, wayland};
use crate::lang::t;
use std::ffi::{c_int, c_long, c_uint, c_ulong};
use std::io::Write;
use std::process::{Command, Stdio};
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Time to learn of new letters, or to read the keys that were sent, for programs that do not tell when they have.
const SETTLE: Duration = Duration::from_millis(120);

fn sleep(ms: u64) { std::thread::sleep(Duration::from_millis(ms)) }

struct Keyboard {
    d: H,
    /// Unused keys: code, the letter it types now, when it was last pressed.
    spare: Vec<(u8, Option<char>, u64)>,
    clock: u64,
}
unsafe impl Send for Keyboard {}
static KEYBOARD: Mutex<Option<Keyboard>> = Mutex::new(None);

fn keysym(c: char) -> c_ulong {
    match c as u32 {
        n @ (0x20..=0x7E | 0xA0..=0xFF) => n as c_ulong,
        9 => 0xFF09,
        n => 0x0100_0000 | n as c_ulong,
    }
}

/// The keys that type nothing. Only those behind the letters: a program that looks for the key of a letter, for a shortcut
/// of its own, takes the first, and that must stay the real one.
fn unused(map: Vec<(u8, Vec<c_ulong>)>) -> Vec<(u8, Option<char>, u64)> {
    map.into_iter().filter(|(code, syms)| *code > 94 && syms.iter().all(|&s| s == 0)).map(|(code, _)| (code, None, 0)).collect()
}

impl Keyboard {
    fn new() -> Option<Keyboard> {
        // a window may close while we ask it something: that must not end the program
        let d = unsafe { XSetErrorHandler(Some(super::keys::error)); XOpenDisplay(null()) };
        if d.is_null() { return None }
        let mut k = Keyboard { d, spare: Vec::new(), clock: 0 };
        k.spare = unused(k.map());
        if k.spare.is_empty() { unsafe { XCloseDisplay(d) }; return None }
        Some(k)
    }

    /// All keys with what they type.
    fn map(&self) -> Vec<(u8, Vec<c_ulong>)> {
        unsafe {
            let (mut min, mut max, mut per) = (0, 0, 0);
            XDisplayKeycodes(self.d, &mut min, &mut max);
            let p = XGetKeyboardMapping(self.d, min as u8, max - min + 1, &mut per);
            if p.is_null() || per < 1 { return Vec::new() }
            let all = std::slice::from_raw_parts(p, ((max - min + 1) * per) as usize);
            let v = all.chunks(per as usize).enumerate().map(|(i, s)| ((min + i as c_int) as u8, s.to_vec())).collect();
            XFree(p.cast());
            v
        }
    }

    /// Another layout may have been chosen since, which takes our letters away and may use some of our keys.
    fn check(&mut self) {
        let map = self.map();
        self.spare.retain_mut(|(code, letter, _)| {
            let Some((_, syms)) = map.iter().find(|m| m.0 == *code) else { return false };
            if letter.is_some_and(|l| syms[0] == keysym(l)) { return true }
            *letter = None;
            syms.iter().all(|&s| s == 0)
        });
        if self.spare.is_empty() { self.spare = unused(map) }
    }

    /// Neighbours in one call: every call makes all programs read the keyboard again.
    fn set(&self, mut keys: Vec<(u8, c_ulong)>) {
        keys.sort();
        for run in keys.chunk_by(|a, b| a.0 + 1 == b.0) {
            let syms: Vec<c_ulong> = run.iter().flat_map(|k| [k.1, k.1]).collect();
            unsafe { XChangeKeyboardMapping(self.d, run[0].0 as c_int, 2, syms.as_ptr(), run.len() as c_int) };
        }
        unsafe { XSync(self.d, 0) };
    }

    /// A list of windows or names that a window has.
    fn property(&self, window: c_ulong, name: c_ulong) -> Vec<c_ulong> {
        unsafe {
            let (mut ty, mut format, mut n, mut left, mut p) = (0, 0, 0, 0, null_mut());
            if XGetWindowProperty(self.d, window, name, 0, 64, 0, 0, &mut ty, &mut format, &mut n, &mut left, &mut p) != 0 || p.is_null() { return Vec::new() }
            let v = if format == 32 { std::slice::from_raw_parts(p as *const c_ulong, n as usize).to_vec() } else { Vec::new() };
            XFree(p);
            v
        }
    }

    /// Waits until the window in front has read all that was sent to it. Window managers ask the same way whether a program
    /// still answers: the question stands in line behind the keys. Programs that do not take part just get some time.
    fn caught_up(&mut self, otherwise: Duration) {
        unsafe {
            let atom = |n: &std::ffi::CStr| XInternAtom(self.d, n.as_ptr(), 0);
            let (ping, protocols, root) = (atom(c"_NET_WM_PING"), atom(c"WM_PROTOCOLS"), XDefaultRootWindow(self.d));
            // the keyboard may be with a part of the window; the window manager's word on it can come late
            let (mut window, mut revert) = (0, 0);
            XGetInputFocus(self.d, &mut window, &mut revert);
            while window > 1 && window != root && !self.property(window, protocols).contains(&ping) {
                let (mut top, mut parent, mut children, mut n) = (0, 0, null_mut(), 0);
                if XQueryTree(self.d, window, &mut top, &mut parent, &mut children, &mut n) == 0 { parent = 0 }
                if !children.is_null() { XFree(children.cast()); }
                window = parent;
            }
            let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() % 1000_000;
            if std::env::var_os("AVATYPE_TRACE").is_some() { let (mut w, mut r) = (0, 0); XGetInputFocus(self.d, &mut w, &mut r); eprintln!("{} focus {w:x} asks {window:x} spare {}", now(), self.spare.len()) }
            if window <= 1 || window == root { return std::thread::sleep(otherwise) }
            self.clock += 1;
            let stamp = self.clock as c_long;
            XSelectInput(self.d, root, 1 << 19); // the answer goes to the root window
            let mut e: XEvent = std::mem::zeroed();
            e.client = XClientMessageEvent { ty: 33, serial: 0, send_event: 1, display: self.d, window, message: protocols, format: 32, data: [ping as c_long, stamp, window as c_long, 0, 0] };
            XSendEvent(self.d, window, 0, 0, &mut e);
            XFlush(self.d);
            let until = Instant::now() + Duration::from_secs(4);
            'wait: while Instant::now() < until {
                while XPending(self.d) > 0 {
                    XNextEvent(self.d, &mut e);
                    if e.ty == 33 && e.client.message == protocols && e.client.data[0] == ping as c_long && e.client.data[1] == stamp { break 'wait }
                }
                sleep(2);
            }
            if std::env::var_os("AVATYPE_TRACE").is_some() { eprintln!("{} answered", now()) }
            XSelectInput(self.d, root, 0);
            XSync(self.d, 1);
        }
    }

    /// Gives keys to these letters, at most as many as there are keys.
    fn learn(&mut self, need: &[char]) {
        let missing: Vec<char> = need.iter().copied().filter(|c| !self.spare.iter().any(|s| s.1 == Some(*c))).collect();
        if missing.is_empty() { return }
        let mut free: Vec<usize> = (0..self.spare.len()).filter(|&i| self.spare[i].1.is_none_or(|l| !need.contains(&l))).collect();
        free.sort_by_key(|&i| (self.spare[i].2, self.spare[i].1.is_some())); // the longest unused first
        // a key about to change must have been read by now
        if missing.iter().zip(&free).any(|(_, &i)| self.spare[i].2 > 0) { self.caught_up(SETTLE * 2) }
        let mut keys = Vec::new();
        for (&c, &i) in missing.iter().zip(&free) {
            keys.push((self.spare[i].0, keysym(c)));
            self.spare[i].1 = Some(c);
        }
        // the more changes, the longer the programs and the window manager are busy with them
        let wait = SETTLE + Duration::from_millis(8) * keys.len() as u32;
        self.set(keys);
        self.caught_up(wait);
    }

    fn press(&self, code: u8, down: bool) { unsafe { XTestFakeKeyEvent(self.d, code as c_uint, down as c_int, 0) }; }

    fn modifiers(&self) -> c_uint {
        let (mut w1, mut w2, mut a, mut b, mut c, mut d, mut mask) = (0, 0, 0, 0, 0, 0, 0);
        unsafe { XQueryPointer(self.d, XDefaultRootWindow(self.d), &mut w1, &mut w2, &mut a, &mut b, &mut c, &mut d, &mut mask) };
        mask
    }

    fn type_text(&mut self, text: &str) {
        // the shortcut's own modifiers would turn letters into shortcuts: wait until they are up
        let until = Instant::now() + Duration::from_secs(3);
        while self.modifiers() & 0x4D != 0 && Instant::now() < until { sleep(15) }
        self.check();
        if self.spare.is_empty() { return hint(text) }
        unsafe {
            let code = |sym| XKeysymToKeycode(self.d, sym);
            let (shift, enter, caps) = (code(0xFFE1), code(0xFF0D), code(0xFFE5));
            // Caps Lock would make English letters large
            let locked = self.modifiers() & 2 != 0 && caps != 0;
            if locked { self.press(caps, true); self.press(caps, false) }
            let letters: Vec<char> = text.chars().filter(|c| *c == '\n' || *c == '\t' || !c.is_control()).collect();
            let mut rest = &letters[..];
            while !rest.is_empty() {
                // as many letters as there are keys for
                let mut need: Vec<char> = Vec::new();
                let n = rest.iter().take_while(|&&c| {
                    if c != '\n' && !need.contains(&c) { if need.len() == self.spare.len() { return false } need.push(c) }
                    true
                }).count();
                self.learn(&need);
                for &c in &rest[..n] {
                    if c == '\n' {
                        // Shift+Enter: a new line everywhere, where Enter alone would send a chat message
                        self.press(shift, true);
                        self.press(enter, true);
                        self.press(enter, false);
                        self.press(shift, false);
                    } else if let Some(s) = self.spare.iter_mut().find(|s| s.1 == Some(c)) {
                        self.clock += 1;
                        s.2 = self.clock;
                        let code = s.0;
                        self.press(code, true);
                        self.press(code, false);
                    }
                    XFlush(self.d);
                    sleep(2); // some programs lose keys that come all at once
                }
                rest = &rest[n..];
            }
            if locked { self.press(caps, true); self.press(caps, false) }
            XSync(self.d, 0);
        }
    }
}

/// Learns the usual letters before the first text, when nobody waits for it. On X11.
pub fn warm(persian: bool) {
    let usual = if persian { " ابپتثجچحخدذرزژسشصضطظعغفقکگلمنوهیآئ\u{200C}.،؟؛:" } else { " etaoinshrdlucmfwypvbgkjqxz.,?'ITAWH" };
    let Ok(mut k) = KEYBOARD.lock() else { return };
    if k.is_none() { *k = Keyboard::new() }
    if let Some(k) = &mut *k { let n = k.spare.len(); k.learn(&usual.chars().take(n).collect::<Vec<_>>()) }
}

/// Gives the keys back. For the end of the program.
pub fn restore() {
    if let Ok(mut k) = KEYBOARD.lock() && let Some(mut k) = k.take() {
        if k.spare.iter().any(|s| s.2 > 0) { k.caught_up(SETTLE) } // the last text may still be on its way
        k.set(k.spare.iter().filter(|s| s.1.is_some()).map(|s| (s.0, 0)).collect());
        unsafe { XCloseDisplay(k.d) };
    }
}

/// Puts the text where Ctrl+V and Shift+Insert find it.
pub fn copy(text: &str) -> bool {
    let tool = |primary: bool| {
        let mut c = Command::new("wl-copy");
        if primary { c.arg("--primary"); }
        let Ok(mut child) = c.args(["--type", "text/plain;charset=utf-8"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return false };
        let sent = child.stdin.take().is_some_and(|mut i| i.write_all(text.as_bytes()).is_ok());
        sent && child.wait().is_ok_and(|s| s.success())
    };
    if wayland() && has("wl-copy") && tool(false) { tool(true); return true }
    let (text, (tx, rx)) = (super::c(text), std::sync::mpsc::channel());
    let put = move || unsafe {
        for a in [gdk_atom_intern(c"CLIPBOARD".as_ptr(), 0), gdk_atom_intern(c"PRIMARY".as_ptr(), 0)] { gtk_clipboard_set_text(gtk_clipboard_get(a), text.as_ptr(), -1) }
        let _ = tx.send(());
    };
    if super::app::on_main() { put(); return true }
    later(put);
    let ok = rx.recv_timeout(Duration::from_secs(2)).is_ok();
    sleep(80); // the desktop hears of it
    ok
}

/// It could not be typed: leaves it on the clipboard and says so.
fn hint(text: &str) {
    let ok = copy(text);
    later(move || super::app::hint(if ok { t!("متن کپی شد. Ctrl+V را بزنید.", "The text is copied. Press Ctrl+V.") } else { t!("متن در «متن‌های اخیر» است.", "The text is in the recent texts.") }));
}

/// `wtype` works on Sway, Hyprland and others, not on GNOME and KDE.
fn wtype(text: &str) -> bool {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    if desktop.split(':').any(|d| d == "GNOME" || d == "KDE") || !has("wtype") { return false }
    let mut c = Command::new("wtype");
    c.args(["-s", "120"]); // the first letter is lost if the program has not yet heard of the new keyboard
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 { c.args(["-M", "shift", "-k", "Return", "-m", "shift"]); }
        // what begins with "-" would be taken for an option
        let mut line = line;
        while let Some(rest) = line.strip_prefix('-') { c.args(["-k", "minus"]); line = rest }
        if !line.is_empty() { c.arg(line); }
    }
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

pub fn type_text(text: &str) {
    if wayland() {
        if wtype(text) || (copy(text) && portal::paste()) { return }
        return hint(text);
    }
    let Ok(mut k) = KEYBOARD.lock() else { return };
    if k.is_none() { *k = Keyboard::new() }
    match &mut *k { Some(k) => k.type_text(text), None => { drop(k); hint(text) } }
}
