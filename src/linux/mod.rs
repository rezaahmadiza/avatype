//! The program on Linux: GTK 3 windows, X11 for the shortcut and typing, PulseAudio (or PipeWire) for the microphone.
//! On Wayland the button lives in XWayland, and typing and the shortcut go through the desktop's portals.
use std::ffi::{CStr, CString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub mod app;
mod bubble;
mod ffi;
mod keys;
pub mod media;
pub mod menu;
pub mod net;
pub mod panel;
mod portal;
pub mod pulse;
mod settings;
mod setup;
mod tray;
mod typing;

/// The shared code names the handle type of Windows.
pub mod win { pub type H = *mut std::ffi::c_void; }

/// Name of the program for the desktop: of its .desktop file and its icon.
pub const ID: &str = "io.github.rezaahmadiza.AvaType";

/// A folder of the XDG base directories; `default`: its place in the home folder.
pub fn home(var: &str, default: &str) -> PathBuf {
    match std::env::var_os(var).map(PathBuf::from) {
        Some(p) if p.is_absolute() => p,
        _ => PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(default),
    }
}

pub fn wayland() -> bool {
    static W: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *W.get_or_init(|| std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty()) && std::env::var("XDG_SESSION_TYPE").as_deref() != Ok("x11"))
}

pub fn c(s: &str) -> CString { CString::new(s.replace('\0', "")).unwrap_or_default() }
pub fn c_path(p: &Path) -> CString { CString::new(p.as_os_str().as_bytes()).unwrap_or_default() }
/// A string glib made for us; frees it.
pub unsafe fn take(p: *mut std::ffi::c_char) -> Option<Vec<u8>> {
    if p.is_null() { return None }
    unsafe {
        let v = CStr::from_ptr(p).to_bytes().to_vec();
        ffi::g_free(p.cast());
        Some(v)
    }
}
pub unsafe fn take_path(p: *mut std::ffi::c_char) -> Option<PathBuf> { unsafe { take(p) }.map(|v| std::ffi::OsString::from_vec(v).into()) }

/// Whether a program is there to be run.
pub fn has(program: &str) -> bool { std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(program).is_file())) }

/// Starts a program and does not wait for it.
pub fn start(mut c: Command) -> bool {
    match c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        Ok(mut child) => { std::thread::spawn(move || child.wait()); true }
        Err(_) => false,
    }
}

/// The program's button as a picture.
pub fn icon_png(to: &Path, size: usize) {
    let mut px = vec![0u32; size * size];
    crate::draw::render(&mut px, size, crate::draw::Look::Idle, 0.0, 0.0);
    unsafe {
        let s = ffi::cairo_image_surface_create_for_data(px.as_mut_ptr().cast(), 0, size as i32, size as i32, size as i32 * 4);
        ffi::cairo_surface_write_to_png(s, c_path(to).as_ptr());
        ffi::cairo_surface_destroy(s);
    }
}
