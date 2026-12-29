//! The shortcut that works in every program.
use super::ffi::*;
use super::{portal, wayland};
use crate::shared::HOTKEYS;
use std::cell::RefCell;
use std::ffi::{c_int, c_uint, c_ulong};
use std::ptr::null;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering::Relaxed};

/// Modifiers (1 shift, 4 control, 8 alt), key symbol, its usual place, and its name for the portal: of each in `HOTKEYS`.
const KEYS: [(c_uint, c_ulong, u8, &str); HOTKEYS.len()] =
    [(5, 0x20, 65, "CTRL+SHIFT+space"), (12, 0x20, 65, "CTRL+ALT+space"), (12, 0x76, 55, "CTRL+ALT+v"), (0, 0xFFC5, 74, "F8"), (0, 0xFFC6, 75, "F9")];
/// Caps Lock and Num Lock must not matter.
const LOCKS: [c_uint; 4] = [0, 2, 16, 18];

struct Grab { d: H, code: u8, mods: c_uint, down: bool }
thread_local!(static GRAB: RefCell<Option<Grab>> = const { RefCell::new(None) });
static FAILED: AtomicBool = AtomicBool::new(false);
/// Only errors of this connection are about the shortcut; typing has its own, at the same time.
static MINE: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());

/// X11 ends the program at any error unless told otherwise. One is expected: the key is taken.
pub unsafe extern "C" fn error(d: H, _: H) -> c_int {
    if d as *mut std::ffi::c_void == MINE.load(Relaxed) { FAILED.store(true, Relaxed) }
    0
}

/// Gives the shortcut back, for the end of the program.
pub fn release() {
    GRAB.with_borrow(|g| if let Some(g) = g && g.code != 0 {
        unsafe { for l in LOCKS { XUngrabKey(g.d, g.code as c_int, g.mods | l, XDefaultRootWindow(g.d)); } XSync(g.d, 0); }
    });
}

unsafe extern "C" fn ready(_: c_int, _: c_int, _: H) -> c_int {
    let mut pressed = false;
    GRAB.with_borrow_mut(|g| if let Some(g) = g {
        unsafe {
            while XPending(g.d) > 0 {
                let mut e: XEvent = std::mem::zeroed();
                XNextEvent(g.d, &mut e);
                match e.ty {
                    2 if e.key.keycode == g.code as c_uint => { pressed |= !g.down; g.down = true } // once while it is held
                    3 if e.key.keycode == g.code as c_uint => g.down = false,
                    34 => { XRefreshKeyboardMapping(&mut e); }
                    _ => {}
                }
            }
        }
    });
    if pressed { super::app::app(|a| a.toggle()); }
    1
}

/// Takes the shortcut; false: another program has it. On Wayland the desktop decides, and may ask.
pub fn set(k: usize) -> bool {
    if wayland() {
        std::thread::spawn(move || portal::shortcut(KEYS[k].3));
        // still useful there: it works while an X11 program has the focus
    }
    GRAB.with_borrow_mut(|g| unsafe {
        if g.is_none() {
            XSetErrorHandler(Some(error));
            let d = XOpenDisplay(null());
            if d.is_null() { return false }
            MINE.store(d as *mut std::ffi::c_void, Relaxed);
            XkbSetDetectableAutoRepeat(d, 1, std::ptr::null_mut());
            g_unix_fd_add_full(0, XConnectionNumber(d), 1, ready, std::ptr::null_mut(), None);
            *g = Some(Grab { d, code: 0, mods: 0, down: false });
        }
        let Some(g) = g else { return false };
        let root = XDefaultRootWindow(g.d);
        if g.code != 0 { for l in LOCKS { XUngrabKey(g.d, g.code as c_int, g.mods | l, root); } }
        let (mods, sym, usual, _) = KEYS[k];
        (g.mods, g.code) = (mods, match XKeysymToKeycode(g.d, sym) { 0 => usual, c => c });
        XSync(g.d, 0);
        FAILED.store(false, Relaxed);
        for l in LOCKS { XGrabKey(g.d, g.code as c_int, mods | l, root, 0, 1, 1); }
        XSync(g.d, 0);
        !FAILED.load(Relaxed) || wayland()
    })
}
