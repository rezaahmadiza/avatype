//! Updates from the GitHub releases of the project. Each release carries `latest.txt` (`version=` and `sha256=` of its
//! installer; `linux=`, that of the Linux program), so a check is one small download and needs no API.
use crate::lang::t;
#[cfg(windows)] use crate::lang::tf;
#[cfg(windows)] use crate::win::*;
#[cfg(not(windows))] use crate::linux::net::{get, sha256};
use std::path::PathBuf;
#[cfg(windows)] use std::ptr::{null, null_mut};

pub const PROJECT: &str = "https://github.com/rezaahmadiza/avatype";

#[derive(Clone, Debug, PartialEq)]
pub struct Release { pub version: String, sha256: String }

fn numbers(v: &str) -> Option<Vec<u32>> { v.split('.').map(|x| x.parse().ok()).collect::<Option<Vec<u32>>>().filter(|n| n.len() == 3) }
fn newer(a: &str, than: &str) -> bool { numbers(a).zip(numbers(than)).is_some_and(|(a, b)| a > b) }

fn parse(s: &str) -> Option<Release> {
    let get = |k: &str| s.lines().find_map(|l| l.trim().strip_prefix(k)).map(|v| v.trim().to_lowercase());
    let r = Release { version: get("version=")?, sha256: get(if cfg!(windows) { "sha256=" } else { "linux=" })? };
    (numbers(&r.version).is_some() && r.sha256.len() == 64 && r.sha256.bytes().all(|b| b.is_ascii_hexdigit())).then_some(r)
}

/// A release newer than this program, if there is one.
pub fn check() -> Result<Option<Release>, String> {
    let b = get(&format!("{PROJECT}/releases/latest/download/latest.txt"), 10_000, &|_| {})?;
    let text = String::from_utf8_lossy(&b);
    if cfg!(not(windows)) && text.contains("version=") && !text.contains("linux=") { return Ok(None) } // a release for Windows only
    let r = parse(&text).ok_or(t!("پاسخ سرور قابل خواندن نبود.", "The server's answer could not be read."))?;
    Ok(newer(&r.version, crate::about::VERSION).then_some(r))
}

/// What a release has for this system.
const ASSET: &str = if cfg!(windows) { "AvaType-Setup.exe" } else { "AvaType-Linux-x86_64" };

#[cfg(windows)]
fn file() -> PathBuf { std::env::temp_dir().join("AvaType-Setup.exe") }

/// Not in the shared /tmp, where others could put a file in its place.
#[cfg(not(windows))]
fn file() -> PathBuf { let d = crate::linux::home("XDG_CACHE_HOME", ".cache").join("avatype"); let _ = std::fs::create_dir_all(&d); d.join(ASSET) }

/// Removes the installer of the last update; 1.1.1 and older saved it under the old name.
pub fn clean() { for f in [file(), file().with_file_name("VoiceTyper-Setup.exe")] { let _ = std::fs::remove_file(f); } }

/// Downloads the installer and makes sure it is the one that was published. `progress`: percent.
pub fn download(r: &Release, progress: &dyn Fn(u32)) -> Result<PathBuf, String> {
    let b = get(&format!("{PROJECT}/releases/download/v{}/{ASSET}", r.version), 500_000_000, progress)?;
    if sha256(&b) != r.sha256 { return Err(t!("فایل دانلودشده سالم نبود. دوباره امتحان کنید.", "The downloaded file was damaged. Please try again.").into()) }
    std::fs::write(file(), b).map_err(|e| e.to_string())?;
    Ok(file())
}

#[cfg(windows)]
fn sha256(b: &[u8]) -> String {
    let mut h = [0u8; 32];
    let r = unsafe { BCryptHash(0x41 as H, null(), 0, b.as_ptr(), b.len() as u32, h.as_mut_ptr(), 32) };
    if r != 0 { return String::new() }
    h.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(windows)]
struct Handle(H);
#[cfg(windows)]
impl Drop for Handle { fn drop(&mut self) { if !self.0.is_null() { unsafe { WinHttpCloseHandle(self.0) }; } } }

#[cfg(windows)]
/// An https address, at most `max` bytes. Windows checks the certificate and does not follow a redirect out of https.
fn get(url: &str, max: usize, progress: &dyn Fn(u32)) -> Result<Vec<u8>, String> {
    let (host, path) = url.strip_prefix("https://").and_then(|u| u.split_once('/')).ok_or("bad address")?;
    unsafe {
        let fail = || tf!("ارتباط با گیت‌هاب برقرار نشد (کد {}).\nاینترنت یا فیلترشکن را بررسی کنید.", "GitHub could not be reached (code {}).\nCheck your internet connection or VPN.", GetLastError());
        let some = |h: H| if h.is_null() { Err(fail()) } else { Ok(Handle(h)) };
        let s = some(WinHttpOpen(wide("AvaType").as_ptr(), 4, null(), null(), 0))?; // the proxy of Windows
        WinHttpSetTimeouts(s.0, 15000, 15000, 30000, 30000);
        let c = some(WinHttpConnect(s.0, wide(host).as_ptr(), 443, 0))?;
        let q = some(WinHttpOpenRequest(c.0, wide("GET").as_ptr(), wide(&format!("/{path}")).as_ptr(), null(), null(), null(), 0x0080_0000))?;
        if WinHttpSendRequest(q.0, null(), 0, null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(q.0, null_mut()) == 0 { return Err(fail()) }
        let number = |what: u32| {
            let (mut v, mut n) = (0u32, 4u32);
            (WinHttpQueryHeaders(q.0, what | 0x2000_0000, null(), (&raw mut v).cast(), &mut n, null_mut()) != 0).then_some(v)
        };
        match number(19) {
            Some(200) => {}
            code => return Err(tf!("گیت‌هاب پاسخ درستی نداد (کد {}).", "GitHub gave an unexpected answer (code {}).", code.unwrap_or(0))),
        }
        let total = number(5).map(|n| n as usize);
        let (mut out, mut buf, mut last) = (Vec::new(), vec![0u8; 1 << 16], u32::MAX);
        loop {
            let mut n = 0u32;
            if WinHttpReadData(q.0, buf.as_mut_ptr(), buf.len() as u32, &mut n) == 0 { return Err(fail()) }
            if n == 0 { break }
            out.extend_from_slice(&buf[..n as usize]);
            if out.len() > max { return Err("too large".into()) }
            if let Some(t) = total.filter(|&t| t > 0) {
                let p = (out.len() * 100 / t) as u32;
                if p != last { last = p; progress(p) }
            }
        }
        if total.is_some_and(|t| t != out.len()) { return Err(t!("دانلود ناقص ماند. دوباره امتحان کنید.", "The download was cut short. Please try again.").into()) }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions_and_manifest() {
        assert!(newer("1.0.10", "1.0.9") && newer("1.1.0", "1.0.9") && !newer("1.0.0", "1.0.0") && !newer("0.9.9", "1.0.0") && !newer("x", "1.0.0"));
        let h = "ab".repeat(32);
        let key = if cfg!(windows) { "sha256" } else { "linux" };
        assert_eq!(parse(&format!("version=1.2.3\r\n{key}={}\r\n", h.to_uppercase())), Some(Release { version: "1.2.3".into(), sha256: h.clone() }));
        for bad in ["", "Not Found", &format!("version=1.2/../3\nsha256={h}\nlinux={h}"), "version=1.2.3\nsha256=12\nlinux=12"] { assert_eq!(parse(bad), None) }
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
