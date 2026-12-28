//! Reads any audio or video file Windows can play (Media Foundation) as 16 kHz mono.
use crate::lang::{t, tf};
use crate::win::{*, Com, call};
use std::ffi::c_void;
use std::io::Read;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

type Raw = (u32, u16, u16, [u8; 8]);
const TAIL: [u8; 8] = [0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71];
use crate::win::Guid as G;
const fn g(x: Raw) -> G { G(x.0, x.1, x.2, x.3) }
static MAJOR: G = g((0x48eba18e, 0xf8c9, 0x4687, [0xbf, 0x11, 0x0a, 0x74, 0xc9, 0xf9, 0x6a, 0x8f]));
static SUBTYPE: G = g((0xf7e34c9a, 0x42e8, 0x4714, [0xb7, 0x4b, 0xcb, 0x29, 0xd7, 0x2c, 0x35, 0xe5]));
static AUDIO: G = g((0x73647561, 0, 0x10, TAIL));
static FLOAT: G = g((3, 0, 0x10, TAIL));
static CHANNELS: G = g((0x37e48bf5, 0x645e, 0x4c5b, [0x89, 0xde, 0xad, 0xa9, 0xe2, 0x9b, 0x69, 0x6a]));
static RATE: G = g((0x5faeeae7, 0x0290, 0x4c31, [0x9e, 0x8a, 0xc5, 0x34, 0xf6, 0x8d, 0x9d, 0xba]));

const ANY_AUDIO: u32 = 0xFFFF_FFFD;

fn func(dll: &str, name: &std::ffi::CStr) -> Result<*const c_void, String> {
    let p = unsafe {
        let m = LoadLibraryExW(wide(dll).as_ptr(), null_mut(), 0x800); // system folder only
        if m.is_null() { null() } else { GetProcAddress(m, name.as_ptr().cast()) }
    };
    if p.is_null() { Err(t!("بخش Media Foundation ویندوز نصب نیست (Media Feature Pack).", "Windows is missing Media Foundation (Media Feature Pack).").into()) } else { Ok(p) }
}

pub fn read(path: &Path, cancel: &AtomicBool) -> Result<Vec<f32>, String> {
    let mut start = [0; 4];
    let is_ogg = std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut start)).is_ok() && &start == b"OggS";
    let Some(webm) = is_ogg.then(|| std::fs::read(path).ok()).flatten().and_then(|b| crate::ogg::to_webm(&b)) else {
        return decode(path, path, cancel);
    };
    let tmp = std::env::temp_dir().join(format!("AvaType-{}.webm", std::process::id()));
    std::fs::write(&tmp, webm).map_err(|e| e.to_string())?;
    let r = decode(&tmp, path, cancel);
    let _ = std::fs::remove_file(&tmp);
    r
}

/// `name`: the file to speak of in errors.
fn decode(path: &Path, name: &Path, cancel: &AtomicBool) -> Result<Vec<f32>, String> {
    let ok = |hr: i32| if hr < 0 { Err(tf!("ویندوز نتوانست صدای این فایل را بخواند (کد {hr:08X}).\n{}", "Windows could not read the sound of this file (code {hr:08X}).\n{}", name.display())) } else { Ok(()) };
    unsafe {
        CoInitializeEx(null_mut(), 0);
        let startup: unsafe extern "system" fn(u32, u32) -> i32 = std::mem::transmute(func("mfplat.dll", c"MFStartup")?);
        let new_type: unsafe extern "system" fn(*mut H) -> i32 = std::mem::transmute(func("mfplat.dll", c"MFCreateMediaType")?);
        let open: unsafe extern "system" fn(*const u16, H, *mut H) -> i32 = std::mem::transmute(func("mfreadwrite.dll", c"MFCreateSourceReaderFromURL")?);
        ok(startup(0x0002_0070, 1))?;

        let mut reader = Com(null_mut());
        ok(open(wide(&path.to_string_lossy()).as_ptr(), null_mut(), &mut reader.0))?;
        call!(reader, 4, fn(u32, i32), 0xFFFF_FFFE, 0); // all streams off, then the audio on
        ok(call!(reader, 4, fn(u32, i32), ANY_AUDIO, 1))?;
        let mut want = Com(null_mut());
        ok(new_type(&mut want.0))?;
        ok(call!(want, 24, fn(*const G, *const G), &MAJOR, &AUDIO))?;
        ok(call!(want, 24, fn(*const G, *const G), &SUBTYPE, &FLOAT))?;
        ok(call!(reader, 7, fn(u32, *mut u32, H), ANY_AUDIO, null_mut(), want.0))?;
        let format = || -> Result<(usize, u32), String> {
            let mut t = Com(null_mut());
            ok(call!(reader, 6, fn(u32, *mut H), ANY_AUDIO, &mut t.0))?;
            let (mut ch, mut rate) = (0u32, 0u32);
            ok(call!(t, 7, fn(*const G, *mut u32), &CHANNELS, &mut ch))?;
            ok(call!(t, 7, fn(*const G, *mut u32), &RATE, &mut rate))?;
            if ch == 0 || !(1000..=768_000).contains(&rate) { ok(-1)? }
            Ok((ch as usize, rate))
        };
        let (mut ch, mut rate) = format()?;
        let mut rs = Resampler::new(rate);
        let mut out = Vec::new();
        loop {
            if cancel.load(Relaxed) { return Ok(Vec::new()) }
            let (mut flags, mut time, mut sample) = (0u32, 0i64, Com(null_mut()));
            ok(call!(reader, 9, fn(u32, u32, *mut u32, *mut u32, *mut i64, *mut H), ANY_AUDIO, 0, null_mut(), &mut flags, &mut time, &mut sample.0))?;
            if flags & 1 != 0 { ok(-1)? }
            if flags & 0x20 != 0 {
                let new = format()?;
                if new.1 != rate { rs.finish(&mut out); rs = Resampler::new(new.1); }
                (ch, rate) = new;
            }
            if !sample.0.is_null() {
                let mut buf = Com(null_mut());
                ok(call!(sample, 41, fn(*mut H), &mut buf.0))?;
                let (mut p, mut len) = (null_mut::<f32>(), 0u32);
                ok(call!(buf, 3, fn(*mut *mut f32, *mut u32, *mut u32), &mut p, null_mut(), &mut len))?;
                let mono: Vec<f32> = std::slice::from_raw_parts(p, len as usize / 4).chunks_exact(ch).map(|f| f.iter().sum::<f32>() / ch as f32).collect();
                call!(buf, 4, fn());
                rs.push(&mono, &mut out);
            }
            if flags & 2 != 0 { break }
        }
        rs.finish(&mut out);
        Ok(out)
    }
}

/// Any rate to 16 kHz: windowed-sinc filters, one per output phase.
struct Resampler { up: usize, down: usize, taps: usize, bank: Vec<f32>, buf: Vec<f32>, phase: usize }
impl Resampler {
    fn new(rate: u32) -> Resampler {
        let gcd = { let (mut a, mut b) = (rate as usize, 16000); while b > 0 { (a, b) = (b, a % b) } a };
        let (up, down) = (16000 / gcd, rate as usize / gcd);
        let cut = (16000.0 / rate as f64).min(1.0) * 0.95;
        let half = (16.0 / cut).ceil() as usize;
        let mut bank = Vec::with_capacity(up * half * 2);
        for p in 0..up {
            let row: Vec<f64> = (0..half * 2).map(|i| {
                let x = i as f64 - (half - 1) as f64 - p as f64 / up as f64;
                let a = std::f64::consts::PI * x * cut;
                let sinc = if a.abs() < 1e-9 { 1.0 } else { a.sin() / a };
                sinc * (0.5 + 0.5 * (std::f64::consts::PI * (x / half as f64).clamp(-1.0, 1.0)).cos())
            }).collect();
            let sum: f64 = row.iter().sum();
            bank.extend(row.iter().map(|v| (v / sum) as f32));
        }
        Resampler { up, down, taps: half * 2, bank, buf: vec![0.0; half - 1], phase: 0 }
    }
    fn push(&mut self, x: &[f32], out: &mut Vec<f32>) {
        if self.up == self.down { return out.extend_from_slice(x) }
        self.buf.extend_from_slice(x);
        let mut at = 0;
        while at + self.taps <= self.buf.len() {
            let row = &self.bank[self.phase * self.taps..][..self.taps];
            out.push(row.iter().zip(&self.buf[at..]).map(|(a, b)| a * b).sum());
            self.phase += self.down;
            at += self.phase / self.up;
            self.phase %= self.up;
        }
        self.buf.drain(..at.min(self.buf.len()));
    }
    fn finish(&mut self, out: &mut Vec<f32>) { self.push(&vec![0.0; self.taps / 2], out) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resampling_keeps_length_level_and_blocks_aliases() {
        for rate in [8000u32, 11025, 16000, 22050, 44100, 48000, 96000] {
            let tone = |hz: f32| -> Vec<f32> {
                let x: Vec<f32> = (0..rate).map(|i| (i as f32 * hz * std::f32::consts::TAU / rate as f32).sin()).collect();
                let (mut r, mut out) = (Resampler::new(rate), Vec::new());
                x.chunks(777).for_each(|c| r.push(c, &mut out));
                r.finish(&mut out);
                out
            };
            let rms = |v: &[f32]| (v[2000..14000].iter().map(|x| x * x).sum::<f32>() / 12000.0).sqrt();
            let a = tone(1000.0);
            assert!((a.len() as i32 - 16000).abs() < 40, "{rate}: {}", a.len());
            assert!((rms(&a) - 0.7071).abs() < 0.01, "{rate}: {}", rms(&a));
            if rate > 24000 { assert!(rms(&tone(11000.0)) < 0.01, "{rate} aliases") }
        }
    }
}
