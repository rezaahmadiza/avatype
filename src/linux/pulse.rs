//! The microphone, from PulseAudio or from PipeWire, which speaks the same. The library is loaded when it is needed.
use super::ffi::{H, Str, func, library};
use crate::asr::Msg;
use crate::audio::{BUF, LEVEL, TAIL, emit};
use crate::lang::{t, tf};
use std::ffi::{CStr, c_int};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::time::Instant;

#[repr(C)] struct Spec { format: c_int, rate: u32, channels: u8 }
#[repr(C)] struct Buffers { max: u32, target: u32, pre: u32, min: u32, fragment: u32 }
/// The beginning of pa_source_info.
#[repr(C)] struct Source { name: Str, index: u32, description: Str }

type List = (Vec<(String, String)>, bool);
unsafe extern "C" fn source(_: H, i: *const Source, end: c_int, d: H) {
    unsafe {
        let (list, done) = &mut *(d as *mut List);
        if end != 0 || i.is_null() { *done = true; return }
        let s = |p: Str| if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() };
        let (name, description) = (s((*i).name), s((*i).description));
        // a monitor is what the speakers play, not a microphone
        if !name.ends_with(".monitor") { list.push((name.clone(), if description.is_empty() { name } else { description })) }
    }
}

/// Name for the sound server and name for people.
fn sources() -> Option<Vec<(String, String)>> {
    let l = library(&["libpulse.so.0"])?;
    let new = func!(l, "pa_mainloop_new", fn() -> H)?;
    let api = func!(l, "pa_mainloop_get_api", fn(H) -> H)?;
    let iterate = func!(l, "pa_mainloop_iterate", fn(H, c_int, *mut c_int) -> c_int)?;
    let free = func!(l, "pa_mainloop_free", fn(H))?;
    let context = func!(l, "pa_context_new", fn(H, Str) -> H)?;
    let connect = func!(l, "pa_context_connect", fn(H, Str, c_int, H) -> c_int)?;
    let state = func!(l, "pa_context_get_state", fn(H) -> c_int)?;
    let ask = func!(l, "pa_context_get_source_info_list", fn(H, unsafe extern "C" fn(H, *const Source, c_int, H), H) -> H)?;
    let op_unref = func!(l, "pa_operation_unref", fn(H))?;
    let disconnect = func!(l, "pa_context_disconnect", fn(H))?;
    let unref = func!(l, "pa_context_unref", fn(H))?;
    let mut list: List = (Vec::new(), false);
    unsafe {
        let m = new();
        let c = context(api(m), c"AvaType".as_ptr());
        if connect(c, std::ptr::null(), 0, null_mut()) >= 0 {
            let mut asked = false;
            while !list.1 {
                match state(c) {
                    4 if !asked => { // ready
                        let op = ask(c, source, (&raw mut list).cast());
                        if op.is_null() { break }
                        op_unref(op);
                        asked = true;
                    }
                    5 | 6 => break, // failed, ended
                    _ => {}
                }
                if iterate(m, 1, null_mut()) < 0 { break }
            }
        }
        disconnect(c);
        unref(c);
        free(m);
    }
    Some(list.0)
}

/// Names of the microphones.
pub fn microphones() -> Vec<String> { sources().unwrap_or_default().into_iter().map(|s| s.1).collect() }

/// `mic`: its name; the system's default if empty or not connected. Records until `stop`, plus the tail.
pub fn record(mic: &str, stop: &AtomicBool, tx: &Sender<Msg>) -> Result<(), String> {
    let missing = || -> String { t!("کتابخانهٔ صدا (libpulse) نصب نیست. در اوبونتو و دبیان بستهٔ libpulse0 و در فدورا pulseaudio-libs را نصب کنید.", "The sound library (libpulse) is not installed. Install the package libpulse0 on Ubuntu and Debian, or pulseaudio-libs on Fedora.").into() };
    let l = library(&["libpulse-simple.so.0"]).ok_or_else(missing)?;
    let new = func!(l, "pa_simple_new", fn(Str, Str, c_int, Str, Str, *const Spec, H, *const Buffers, *mut c_int) -> H).ok_or_else(missing)?;
    let read = func!(l, "pa_simple_read", fn(H, *mut i16, usize, *mut c_int) -> c_int).ok_or_else(missing)?;
    let free = func!(l, "pa_simple_free", fn(H)).ok_or_else(missing)?;
    let device = if mic.is_empty() { None } else { sources().and_then(|s| s.into_iter().find(|s| s.1 == mic)).map(|s| super::c(&s.0)) };
    let spec = Spec { format: 3, rate: 16000, channels: 1 }; // 16 bit little endian; the server converts
    let buffers = Buffers { max: u32::MAX, target: u32::MAX, pre: u32::MAX, min: u32::MAX, fragment: BUF as u32 * 2 };
    let mut e = 0;
    let s = unsafe { new(std::ptr::null(), c"AvaType".as_ptr(), 2, device.as_ref().map_or(std::ptr::null(), |d| d.as_ptr()), c"dictation".as_ptr(), &spec, null_mut(), &buffers, &mut e) };
    if s.is_null() { return Err(tf!("میکروفون باز نشد (کد {e}).\n\nاتصال میکروفون و بخش «صدا» در تنظیمات سیستم را بررسی کنید.", "The microphone could not be opened (code {e}).\n\nCheck that it is connected, and the sound settings of your system.")) }
    let (mut buf, mut end, mut result) = ([0i16; BUF], None::<Instant>, Ok(()));
    while end.is_none_or(|e| Instant::now() < e) {
        if unsafe { read(s, buf.as_mut_ptr(), BUF * 2, &mut e) } < 0 {
            // the microphone was pulled out
            result = Err(tf!("ضبط صدا قطع شد (کد {e}).", "Recording was cut off (code {e})."));
            break;
        }
        emit(tx, &buf);
        if end.is_none() && stop.load(Relaxed) { end = Some(Instant::now() + TAIL) }
    }
    unsafe { free(s) };
    LEVEL.store(0, Relaxed);
    result
}
