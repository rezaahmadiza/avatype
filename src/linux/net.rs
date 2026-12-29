//! Downloads through the system's curl (or wget), and checksums.
use super::{ffi, has};
use crate::lang::{t, tf};
use std::io::Read;
use std::process::{Command, Stdio};

/// An https address, at most `max` bytes. The program checks the certificate and stays on https when redirected.
pub fn get(url: &str, max: usize, progress: &dyn Fn(u32)) -> Result<Vec<u8>, String> {
    let fail = |code: i32| tf!("ارتباط با گیت‌هاب برقرار نشد (کد {code}).\nاینترنت یا فیلترشکن را بررسی کنید.", "GitHub could not be reached (code {code}).\nCheck your internet connection or VPN.");
    let curl = has("curl");
    let mut c = if curl {
        let mut c = Command::new("curl");
        // the headers come first in the output: they tell the size
        c.args(["--silent", "--fail", "--include", "--location", "--proto", "=https", "--connect-timeout", "15", "--speed-limit", "100", "--speed-time", "30", url]);
        c
    } else if has("wget") {
        let mut c = Command::new("wget");
        c.args(["--quiet", "--https-only", "--timeout=30", "--tries=1", "-O", "-", url]);
        c
    } else {
        return Err(t!("برای به‌روزرسانی، برنامهٔ curl یا wget لازم است. یکی را نصب کنید.", "Updating needs curl or wget. Please install one of them.").into());
    };
    let mut child = c.stdin(Stdio::null()).stderr(Stdio::null()).stdout(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let mut from = child.stdout.take().ok_or("no output")?;
    let (mut out, mut buf, mut head, mut total, mut last) = (Vec::new(), vec![0u8; 1 << 16], curl, None, u32::MAX);
    loop {
        let n = from.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 { break }
        out.extend_from_slice(&buf[..n]);
        while head {
            // one block of headers for each redirect
            if out.len() < 5 { break }
            if !out.starts_with(b"HTTP/") { head = false; break }
            let Some(end) = out.windows(4).position(|w| w == b"\r\n\r\n") else { break };
            total = length(&out[..end]);
            out.drain(..end + 4);
        }
        if out.len() > max { let _ = child.kill(); let _ = child.wait(); return Err("too large".into()) }
        if let Some(t) = total.filter(|&t| t > 0 && !head) {
            let p = (out.len() * 100 / t).min(100) as u32;
            if p != last { last = p; progress(p) }
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() { return Err(fail(status.code().unwrap_or(-1))) }
    if total.is_some_and(|t| t != out.len()) { return Err(t!("دانلود ناقص ماند. دوباره امتحان کنید.", "The download was cut short. Please try again.").into()) }
    Ok(out)
}
fn length(head: &[u8]) -> Option<usize> {
    String::from_utf8_lossy(head).lines().filter_map(|l| l.split_once(':')).find(|(k, _)| k.eq_ignore_ascii_case("content-length")).and_then(|(_, v)| v.trim().parse().ok())
}

pub fn sha256(b: &[u8]) -> String {
    let s = unsafe { super::take(ffi::g_compute_checksum_for_data(2, b.as_ptr(), b.len())) };
    String::from_utf8(s.unwrap_or_default()).unwrap_or_default()
}
