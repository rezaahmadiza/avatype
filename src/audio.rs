//! Microphone capture (16 kHz mono), or a WAV file played as if it were the microphone (`--input`).
#[cfg(windows)] use crate::{lang::tf, win::*};
use crate::asr::Msg;
use std::path::Path;
#[cfg(windows)] use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::time::Duration;
#[cfg(windows)] use std::time::Instant;
#[cfg(not(windows))] pub use crate::linux::pulse::{microphones, record};

/// Loudness of the last buffer, 0..=1000, for the button's animation.
pub static LEVEL: AtomicU32 = AtomicU32::new(0);

pub const BUF: usize = 800; // 50 ms
#[cfg(windows)]
const COUNT: usize = 20;
/// People press stop on their last syllable: keep listening this long after it.
pub const TAIL: Duration = Duration::from_millis(250);

pub fn emit(tx: &Sender<Msg>, pcm: &[i16]) {
    if pcm.is_empty() { return }
    let f: Vec<f32> = pcm.iter().map(|&s| s as f32 / 32768.0).collect();
    let rms = (f.iter().map(|x| x * x).sum::<f32>() / f.len() as f32).sqrt();
    LEVEL.store(((rms * 6.0).min(1.0) * 1000.0) as u32, Relaxed);
    let _ = tx.send(Msg::Audio(f));
}

#[cfg(windows)]
/// Names of the microphones, in the order of their numbers. Windows cuts them at 31 letters.
pub fn microphones() -> Vec<String> {
    (0..unsafe { waveInGetNumDevs() }).map(|i| {
        let mut c = WaveInCaps { mid: 0, pid: 0, version: 0, name: [0; 32], formats: 0, channels: 0, reserved: 0 };
        unsafe { waveInGetDevCapsW(i as usize, &mut c, size_of::<WaveInCaps>() as u32) };
        String::from_utf16_lossy(c.name.split(|&u| u == 0).next().unwrap_or(&[]))
    }).collect()
}

#[cfg(windows)]
/// `mic`: its name; the Windows default if empty or not connected. Records until `stop`, plus the tail. Err: the microphone could not be opened.
pub fn record(mic: &str, stop: &AtomicBool, tx: &Sender<Msg>) -> Result<(), String> {
    unsafe {
        let ev = CreateEventW(null_mut(), 0, 0, null_mut());
        let fmt = WaveFormat { tag: 1, channels: 1, rate: 16000, bytes_per_sec: 32000, align: 2, bits: 16, extra: 0 };
        let mut h: H = null_mut();
        // CALLBACK_EVENT; the wave mapper converts to 16 kHz: on the default device, or with WAVE_MAPPED on the given one
        let device = microphones().iter().position(|m| !mic.is_empty() && m == mic);
        let r = match device {
            Some(i) => waveInOpen(&mut h, i as u32, &fmt, ev as usize, 0, 0x0005_0004),
            None => waveInOpen(&mut h, u32::MAX, &fmt, ev as usize, 0, 0x0005_0000),
        };
        if r != 0 {
            CloseHandle(ev);
            return Err(tf!("میکروفون باز نشد (کد {r}).\n\nاتصال میکروفون و دسترسی آن را بررسی کنید:\nSettings > Privacy & security > Microphone", "The microphone could not be opened (code {r}).\n\nCheck that it is connected and allowed:\nSettings > Privacy & security > Microphone"));
        }
        let mut data = vec![0i16; BUF * COUNT];
        let base = data.as_mut_ptr();
        let mut hdrs: Vec<WaveHdr> = (0..COUNT)
            .map(|i| WaveHdr { data: base.add(i * BUF), len: (BUF * 2) as u32, recorded: 0, user: 0, flags: 0, loops: 0, next: null_mut(), reserved: 0 })
            .collect();
        let hp = hdrs.as_mut_ptr();
        let n = size_of::<WaveHdr>() as u32;
        for i in 0..COUNT {
            waveInPrepareHeader(h, hp.add(i), n);
            waveInAddBuffer(h, hp.add(i), n);
        }
        let started = waveInStart(h);
        let mut next = 0;
        // the driver writes the headers behind our back, hence the volatile reads
        let mut drain = |requeue: bool| {
            for _ in 0..COUNT {
                let p = hp.add(next);
                if (&raw const (*p).flags).read_volatile() & 1 == 0 { break } // WHDR_DONE
                let got = (&raw const (*p).recorded).read_volatile() as usize / 2;
                emit(tx, std::slice::from_raw_parts((*p).data, got.min(BUF)));
                if requeue { waveInAddBuffer(h, p, n); } else { (&raw mut (*p).flags).write_volatile((*p).flags & !1) }
                next = (next + 1) % COUNT;
            }
        };
        let mut end: Option<Instant> = None;
        while started == 0 && end.is_none_or(|e| Instant::now() < e) {
            WaitForSingleObject(ev, 50);
            drain(true);
            if end.is_none() && stop.load(Relaxed) { end = Some(Instant::now() + TAIL) }
        }
        waveInStop(h);
        drain(false);
        waveInReset(h);
        for i in 0..COUNT { waveInUnprepareHeader(h, hp.add(i), n); }
        waveInClose(h);
        CloseHandle(ev);
        LEVEL.store(0, Relaxed);
        if started != 0 { return Err(tf!("ضبط صدا شروع نشد (کد {started}).", "Recording could not start (code {started}).")) }
    }
    Ok(())
}

/// Plays a file in real time, then silence, until `stop`.
pub fn play(path: &Path, stop: &AtomicBool, tx: &Sender<Msg>) -> Result<(), String> {
    let pcm = read_wav(path)?;
    let mut chunks = pcm.chunks(BUF);
    while !stop.load(Relaxed) {
        emit(tx, chunks.next().unwrap_or(&[0; BUF]));
        std::thread::sleep(Duration::from_millis(50));
    }
    LEVEL.store(0, Relaxed);
    Ok(())
}

/// 16 kHz mono 16-bit PCM only.
pub fn read_wav(path: &Path) -> Result<Vec<i16>, String> {
    let b = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let bad = || format!("{}: need a 16 kHz mono 16-bit PCM WAV", path.display());
    if b.len() < 12 || &b[..4] != b"RIFF" || &b[8..12] != b"WAVE" { return Err(bad()) }
    let (mut at, mut ok) = (12, false);
    while at + 8 <= b.len() {
        let len = u32::from_le_bytes(b[at + 4..at + 8].try_into().unwrap()) as usize;
        let body = &b[at + 8..(at + 8).saturating_add(len).min(b.len())];
        match &b[at..at + 4] {
            b"fmt " => ok = body.len() >= 16 && body[..8] == [1, 0, 1, 0, 0x80, 0x3e, 0, 0] && body[14] == 16,
            b"data" if ok => return Ok(body.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect()),
            _ => {}
        }
        at = at.saturating_add(8 + len + (len & 1));
    }
    Err(bad())
}

pub fn write_wav(path: &Path, pcm: &[f32]) -> std::io::Result<()> {
    let n = pcm.len() as u32 * 2;
    let mut b = Vec::with_capacity(44 + n as usize);
    b.extend(b"RIFF");
    b.extend((36 + n).to_le_bytes());
    b.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    b.extend(16000u32.to_le_bytes());
    b.extend(32000u32.to_le_bytes());
    b.extend(b"\x02\0\x10\0data");
    b.extend(n.to_le_bytes());
    b.extend(pcm.iter().flat_map(|x| ((x * 32768.0) as i16).to_le_bytes()));
    std::fs::write(path, b)
}
