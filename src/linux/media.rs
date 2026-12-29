//! Reads any audio or video file as 16 kHz mono: with ffmpeg if it is installed, else with GStreamer, which most desktops have.
use super::ffi::{self, H, Str, func, library};
use super::{c, c_path, has};
use crate::lang::{t, tf};
use std::ffi::{OsString, c_int};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

pub fn read(path: &Path, cancel: &AtomicBool) -> Result<Vec<f32>, String> {
    std::fs::File::open(path).map_err(|e| format!("{}\n{e}", path.display()))?;
    if let Ok(pcm) = crate::audio::read_wav(path) { return Ok(pcm.iter().map(|&s| s as f32 / 32768.0).collect()) }
    let bytes = if has("ffmpeg") { ffmpeg(path, cancel)? } else { gstreamer(path, cancel)? };
    Ok(bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect())
}

fn unreadable(path: &Path) -> String { tf!("صدای این فایل خوانده نشد.\n{}", "The sound of this file could not be read.\n{}", path.display()) }

fn ffmpeg(path: &Path, cancel: &AtomicBool) -> Result<Vec<u8>, String> {
    let mut file = OsString::from("file:"); // or a name with a colon would be taken for a protocol
    file.push(path);
    let mut child = Command::new("ffmpeg").args(["-v", "quiet", "-nostdin", "-i"]).arg(file).args(["-map", "0:a:0", "-ac", "1", "-ar", "16000", "-f", "f32le", "-"])
        .stdin(Stdio::null()).stderr(Stdio::null()).stdout(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let mut from = child.stdout.take().ok_or("no output")?;
    let (mut out, mut buf) = (Vec::new(), vec![0u8; 1 << 16]);
    loop {
        if cancel.load(Relaxed) { let _ = child.kill(); let _ = child.wait(); return Ok(Vec::new()) }
        match from.read(&mut buf).map_err(|e| e.to_string())? { 0 => break, n => out.extend_from_slice(&buf[..n]) }
    }
    // a damaged end still leaves what came before it
    let ok = child.wait().is_ok_and(|s| s.success());
    if out.is_empty() || (!ok && out.len() < 64000) { Err(unreadable(path)) } else { Ok(out) }
}

fn gstreamer(path: &Path, cancel: &AtomicBool) -> Result<Vec<u8>, String> {
    let missing = || -> String { t!("برای خواندن این فایل، ffmpeg را نصب کنید. در اوبونتو و دبیان:\nsudo apt install ffmpeg", "Install ffmpeg to read this file. On Ubuntu and Debian:\nsudo apt install ffmpeg").into() };
    let l = library(&["libgstreamer-1.0.so.0"]).ok_or_else(missing)?;
    let init = func!(l, "gst_init_check", fn(H, H, H) -> c_int).ok_or_else(missing)?;
    let launch = func!(l, "gst_parse_launch", fn(Str, *mut *mut ffi::GError) -> H).ok_or_else(missing)?;
    let by_name = func!(l, "gst_bin_get_by_name", fn(H, Str) -> H).ok_or_else(missing)?;
    let state = func!(l, "gst_element_set_state", fn(H, c_int) -> c_int).ok_or_else(missing)?;
    let bus = func!(l, "gst_element_get_bus", fn(H) -> H).ok_or_else(missing)?;
    let pop = func!(l, "gst_bus_timed_pop_filtered", fn(H, u64, c_int) -> H).ok_or_else(missing)?;
    let unref = func!(l, "gst_mini_object_unref", fn(H)).ok_or_else(missing)?;
    let out = super::home("XDG_CACHE_HOME", ".cache").join("avatype");
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let out = out.join(format!("audio-{}.raw", std::process::id()));
    let mut e = null_mut();
    let ok = unsafe {
        if init(null_mut(), null_mut(), null_mut()) == 0 { return Err(missing()) }
        let line = c("filesrc name=i ! decodebin ! audioconvert ! audioresample ! audio/x-raw,format=F32LE,channels=1,rate=16000 ! filesink name=o");
        let p = launch(line.as_ptr(), &mut e);
        if !e.is_null() { ffi::g_error_free(e) }
        if p.is_null() { return Err(missing()) }
        for (name, file) in [(c"i", path), (c"o", &out)] {
            let x = by_name(p, name.as_ptr());
            if !x.is_null() {
                ffi::g_object_set(x, c"location".as_ptr(), c_path(file).as_ptr(), null_mut::<u8>());
                ffi::g_object_unref(x);
            }
        }
        state(p, 4); // play
        let b = bus(p);
        let ok = loop {
            if cancel.load(Relaxed) { break true }
            let m = pop(b, 0, 2); // an error
            if !m.is_null() { unref(m); break false }
            let m = pop(b, 200_000_000, 1); // the end
            if !m.is_null() { unref(m); break true }
        };
        state(p, 1);
        ffi::g_object_unref(b);
        ffi::g_object_unref(p);
        ok
    };
    let bytes = std::fs::read(&out);
    let _ = std::fs::remove_file(&out);
    match bytes {
        _ if cancel.load(Relaxed) => Ok(Vec::new()),
        Ok(b) if ok && !b.is_empty() => Ok(b),
        // most often a format GStreamer has no decoder for
        _ => Err(format!("{}\n\n{}", unreadable(path), missing())),
    }
}
