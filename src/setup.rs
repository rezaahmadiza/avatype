//! Installs the program for the current user (no administrator needed) and removes it. The installer is the program
//! itself under a name with "setup" in it: it copies itself.
use crate::about::{AUTHOR, SITE, VERSION};
use crate::panel::{Item::*, show};
use crate::win::{*, Com, call};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::time::Duration;

const NAME: &str = "AvaType";
/// The name until 1.1.1. Installing replaces such a copy.
pub const OLD: &str = "VoiceTyper";
const DESKTOP: i32 = 0x10;
const START_MENU: i32 = 2;

fn folder(name: &str) -> PathBuf { PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Programs").join(name) }
fn program(name: &str) -> PathBuf { folder(name).join(format!("{name}.exe")) }
fn entry(name: &str) -> Vec<u16> { wide(&format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{name}")) }
fn on_desktop() -> bool { [NAME, OLD].iter().any(|n| shortcut(n, DESKTOP).is_some_and(|s| s.exists())) }
fn starts_with_windows() -> bool { [NAME, OLD].iter().any(|n| crate::autostart_path(n).is_some()) }

fn shortcut(name: &str, place: i32) -> Option<PathBuf> {
    let mut b = [0u16; 260];
    let ok = unsafe { SHGetFolderPathW(null_mut(), place, null_mut(), 0, b.as_mut_ptr()) } == 0;
    let n = b.iter().position(|&c| c == 0)?;
    ok.then(|| PathBuf::from(String::from_utf16_lossy(&b[..n])).join(format!("{name}.lnk")))
}

fn make_shortcut(at: &Path, to: &Path) -> Result<(), String> {
    static LINK: Guid = Guid(0x00021401, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
    static ILINK: Guid = Guid(0x000214F9, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
    static IFILE: Guid = Guid(0x0000010B, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
    let ok = |hr: i32| if hr < 0 { Err(format!("میانبر ساخته نشد (کد {hr:08X}).\n{}", at.display())) } else { Ok(()) };
    let w = |p: &Path| wide(&p.to_string_lossy());
    unsafe {
        CoInitializeEx(null_mut(), 2);
        let (mut link, mut file) = (Com(null_mut()), Com(null_mut()));
        ok(CoCreateInstance(&LINK, null_mut(), 1, &ILINK, &mut link.0))?;
        ok(call!(link, 20, fn(*const u16), w(to).as_ptr()))?; // SetPath
        ok(call!(link, 9, fn(*const u16), w(to.parent().unwrap_or(to)).as_ptr()))?; // SetWorkingDirectory
        ok(call!(link, 7, fn(*const u16), wide("تبدیل گفتار به متن").as_ptr()))?; // SetDescription
        ok(call!(link, 0, fn(*const Guid, *mut H), &IFILE, &mut file.0))?;
        ok(call!(file, 6, fn(*const u16, i32), w(at).as_ptr(), 1)) // Save
    }
}

/// Asks a running copy to close.
pub fn close_running(name: &str) {
    for _ in 0..100 {
        let h = unsafe { FindWindowW(wide(name).as_ptr(), wide(name).as_ptr()) };
        if h.is_null() { return }
        unsafe { PostMessageW(h, 0x10, 0, 0) };
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Tries for a while: a program that has just closed holds its file a little longer.
fn retry(what: &str, mut f: impl FnMut() -> std::io::Result<()>) -> Result<(), String> {
    let mut left = 40;
    loop {
        match f() {
            Ok(()) => return Ok(()),
            Err(_) if left > 0 => { left -= 1; std::thread::sleep(Duration::from_millis(150)) }
            Err(e) => return Err(format!("{what}\n{e}")),
        }
    }
}

fn put(desktop: bool, autostart: bool) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let (dir, exe, new) = (folder(NAME), program(NAME), folder(NAME).join("AvaType.new"));
    let failed = format!("فایل‌ها کپی نشدند:\n{}", dir.display());
    let bytes = std::fs::read(&me).map_err(|e| format!("{failed}\n{e}"))?;
    std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&new, &bytes)).map_err(|e| format!("{failed}\n{e}"))?;
    for n in [NAME, OLD] { close_running(n) } // only now, when the new version is ready
    retry(&failed, || std::fs::rename(&new, &exe))?;
    std::fs::write(dir.join("LICENSE.txt"), concat!(include_str!("../LICENSE"), "\n\nThe font Vazirmatn, carried in the program:\n\n", include_str!("../fonts/OFL.txt"))).map_err(|e| format!("{failed}\n{e}"))?;

    if let Some(s) = shortcut(NAME, START_MENU) { make_shortcut(&s, &exe)? }
    if let Some(s) = shortcut(NAME, DESKTOP) {
        if desktop { make_shortcut(&s, &exe)? } else { let _ = std::fs::remove_file(s); }
    }
    crate::set_autostart(autostart, &exe);
    let quoted = format!("\"{}\"", exe.display());
    for (k, v) in [
        ("DisplayName", NAME), ("DisplayVersion", VERSION), ("Publisher", AUTHOR), ("URLInfoAbout", SITE), ("DisplayIcon", &quoted),
        ("InstallLocation", &dir.to_string_lossy()), ("UninstallString", &format!("{quoted} --uninstall")),
        ("QuietUninstallString", &format!("{quoted} --uninstall --quiet")),
    ] {
        let v = wide(v);
        unsafe { RegSetKeyValueW(crate::HKCU, entry(NAME).as_ptr(), wide(k).as_ptr(), 1, v.as_ptr().cast(), v.len() as u32 * 2) };
    }
    for (k, v) in [("EstimatedSize", bytes.len() as u32 / 1024), ("NoModify", 1), ("NoRepair", 1)] {
        unsafe { RegSetKeyValueW(crate::HKCU, entry(NAME).as_ptr(), wide(k).as_ptr(), 4, (&raw const v).cast(), 4) };
    }
    // the new copy is complete: the one with the old name can go
    crate::config::adopt();
    crate::remove_autostart(OLD);
    let _ = remove(OLD);
    Ok(())
}

/// Starts the program; the old one if the new one could not be installed.
fn start() {
    let name = if program(NAME).exists() { NAME } else { OLD };
    let _ = std::process::Command::new(program(name)).current_dir(folder(name)).spawn();
}

/// The program updates itself: no questions, and it starts again.
pub fn update() -> i32 {
    let r = put(on_desktop(), starts_with_windows());
    if let Err(e) = &r { crate::message(null_mut(), &format!("به‌روزرسانی انجام نشد.\n\n{e}")) }
    start();
    r.is_err() as i32
}

/// `quiet`: no windows, the default choices. Returns the exit code.
pub fn install(quiet: bool) -> i32 {
    let update = program(NAME).exists() || program(OLD).exists();
    let auto = starts_with_windows();
    let desktop = !update || on_desktop(); // an update keeps what the user chose
    if quiet { return put(desktop, auto).is_err() as i32 }
    let title = format!("نصب AvaType نسخهٔ {VERSION}");
    let (answer, checks) = show("نصب AvaType", &[
        Title(&title),
        Text("تبدیل گفتار فارسی و انگلیسی به متن، در هر برنامه‌ای و بدون اینترنت."),
        Text(if update { "نسخهٔ نصب‌شده به‌روز می‌شود. تنظیمات و واژه‌نامهٔ شما حفظ می‌شود." } else { "برنامه فقط برای کاربر فعلی نصب می‌شود و به دسترسی مدیر نیاز ندارد." }),
        Check("میانبر روی دسکتاپ", desktop),
        Check("اجرا هنگام روشن شدن ویندوز", auto),
        Check("اجرای برنامه بعد از نصب", true),
        Link(&format!("تهیه و برنامه‌نویسی: {AUTHOR}  -"), SITE),
    ], &[if update { "به‌روزرسانی" } else { "نصب" }, "انصراف"]);
    if answer != 1 { return 1 }
    match put(checks[0], checks[1]) {
        Err(e) => { crate::message(null_mut(), &format!("نصب انجام نشد.\n\n{e}")); 1 }
        Ok(()) => {
            if checks[2] { start() }
            show("نصب AvaType", &[
                Title("نصب تمام شد"),
                Text("برنامه را از منوی Start با نام AvaType باز کنید. برای شروع، روی دکمهٔ شناور کلیک کنید یا Ctrl+Shift+Space را بزنید و حرف بزنید."),
                Text("راست‌کلیک روی دکمه همهٔ امکانات و تنظیمات را نشان می‌دهد."),
            ], &["پایان"]);
            0
        }
    }
}

/// Removes an installed copy, its shortcuts and its registry entries; not the settings.
fn remove(name: &str) -> Result<(), String> {
    close_running(name);
    let (dir, exe) = (folder(name), program(name));
    if crate::autostart_path(name).is_some_and(|p| p.eq_ignore_ascii_case(&format!("\"{}\"", exe.display()))) { crate::remove_autostart(name) }
    for s in [DESKTOP, START_MENU] { if let Some(s) = shortcut(name, s) { let _ = std::fs::remove_file(s); } }
    unsafe { RegDeleteTreeW(crate::HKCU, entry(name).as_ptr()) };
    // a running program cannot delete its own file, but can move it: to the temp folder, where it goes a moment later
    let tmp = std::env::temp_dir().join(format!("{name}-old-{}.exe", std::process::id()));
    let r = if exe.exists() { retry("فایل برنامه حذف نشد:", || std::fs::rename(&exe, &tmp).or_else(|_| std::fs::remove_file(&exe))) } else { Ok(()) };
    for f in ["LICENSE.txt".into(), format!("{name}.new")] { let _ = std::fs::remove_file(dir.join(f)); }
    let _ = std::env::set_current_dir(std::env::temp_dir()); // or this process would hold the folder
    // only if nothing of the user's is in it; the copy that was closed may hold it a moment longer
    for _ in 0..30 {
        if std::fs::remove_dir(&dir).is_ok() || std::fs::read_dir(&dir).map_or(true, |mut d| d.next().is_some()) { break }
        std::thread::sleep(Duration::from_millis(100));
    }
    if tmp.exists() {
        let _ = std::process::Command::new("cmd.exe").raw_arg(format!("/d /c ping -n 4 127.0.0.1 >nul & del /f /q \"{}\"", tmp.display()))
            .creation_flags(0x0800_0000).spawn(); // no console window
    }
    r
}

pub fn uninstall(quiet: bool) -> i32 {
    let mut settings = false;
    if !quiet {
        let (answer, checks) = show("حذف AvaType", &[
            Title("حذف AvaType"),
            Text("برنامه و میانبرهای آن از این کامپیوتر حذف شوند؟"),
            Check("تنظیمات و واژه‌نامهٔ من هم پاک شود", false),
        ], &["حذف", "انصراف"]);
        if answer != 1 { return 1 }
        settings = checks[0];
    }
    let r = remove(NAME);
    if settings {
        let d = crate::config::dir();
        for f in ["config.txt", "words.txt", "debug/last.wav", "debug/log.txt"] { let _ = std::fs::remove_file(d.join(f)); }
        let _ = std::fs::remove_dir(d.join("debug"));
        let _ = std::fs::remove_dir(d);
    }
    let code = match r {
        Ok(()) => { if !quiet { show("حذف AvaType", &[Title("برنامه حذف شد")], &["پایان"]); } 0 }
        Err(e) => { if !quiet { crate::message(null_mut(), &e) } 1 }
    };
    code
}

/// Whether this copy is the installer.
pub fn is_setup() -> bool {
    std::env::current_exe().is_ok_and(|p| p.file_stem().is_some_and(|s| s.to_string_lossy().to_lowercase().contains("setup")))
}
