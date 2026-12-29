//! Installing for this user only, without root: the program, its entry among the applications and its icon.
use super::{ID, home, icon_png, start};
use crate::about::VERSION;
use crate::lang::{t, tf};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

fn bin() -> PathBuf { home("", ".local/bin").join("avatype") }
fn data() -> PathBuf { home("XDG_DATA_HOME", ".local/share") }
fn entry() -> PathBuf { data().join(format!("applications/{ID}.desktop")) }
fn icon() -> PathBuf { data().join(format!("icons/hicolor/256x256/apps/{ID}.png")) }
fn startup() -> PathBuf { home("XDG_CONFIG_HOME", ".config").join(format!("autostart/{ID}.desktop")) }

fn write(p: &Path, s: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(p.parent().unwrap_or(Path::new("/")))?;
    std::fs::write(p, s)
}
/// A path as an argument of `Exec`.
fn quoted(p: &Path) -> String {
    let s: String = p.to_string_lossy().chars().flat_map(|c| match c {
        '"' | '`' | '$' => vec!['\\', '\\', c],
        '\\' => vec!['\\'; 4],
        '%' => vec!['%', '%'],
        c => vec![c],
    }).collect();
    format!("\"{s}\"")
}
fn desktop(exe: &Path) -> String {
    let exe = quoted(exe);
    format!("[Desktop Entry]\nType=Application\nName=AvaType\nName[fa]=آواتایپ\nGenericName=Voice typing\nGenericName[fa]=تایپ صوتی\nComment=Speak, and it is typed where your cursor is\nComment[fa]=حرف بزنید تا همان‌جا که مکان‌نما هست نوشته شود\nExec={exe}\nIcon={ID}\nTerminal=false\nCategories=Utility;Accessibility;\nKeywords=voice;speech;dictation;microphone;\nStartupNotify=false\nStartupWMClass={ID}\nActions=toggle;\n\n[Desktop Action toggle]\nName=Start or stop dictation\nName[fa]=شروع یا پایان تایپ صوتی\nExec={exe} --toggle\n")
}

pub fn autostart() -> bool { startup().exists() }
pub fn set_autostart(on: bool) {
    let exe = if bin().exists() { Some(bin()) } else { std::env::current_exe().ok() };
    let _ = match exe {
        Some(exe) if on => write(&startup(), &format!("[Desktop Entry]\nType=Application\nName=AvaType\nExec={}\nIcon={ID}\nX-GNOME-Autostart-enabled=true\n", quoted(&exe))),
        _ => std::fs::remove_file(startup()),
    };
}

/// Ends the running program and waits for it.
fn close_running() {
    for _ in 0..50 {
        if !super::app::tell("quit") { return }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn put() -> Result<(), String> {
    let (me, to) = (std::env::current_exe().map_err(|e| e.to_string())?, bin());
    close_running();
    if me != to {
        // beside it and then over it: never half a program
        let new = to.with_file_name(".avatype.new");
        let copy = || -> std::io::Result<()> {
            std::fs::create_dir_all(to.parent().unwrap_or(Path::new("/")))?;
            std::fs::copy(&me, &new)?;
            std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755))?;
            std::fs::rename(&new, &to)
        };
        copy().map_err(|e| { let _ = std::fs::remove_file(&new); format!("{}: {e}", to.display()) })?;
    }
    write(&entry(), &desktop(&to)).map_err(|e| e.to_string())?;
    let _ = std::fs::create_dir_all(icon().parent().unwrap_or(Path::new("/")));
    icon_png(&icon(), 256);
    if autostart() { set_autostart(true) } // it may name another place
    refresh();
    Ok(())
}
/// The menus of the desktop notice by themselves sooner or later.
fn refresh() {
    let mut c = Command::new("update-desktop-database");
    c.arg(data().join("applications"));
    start(c);
}

pub fn install(quiet: bool, after_update: bool) -> i32 {
    match put() {
        Ok(()) => {
            println!("{}", tf!("AvaType {VERSION} در {} نصب شد و در فهرست برنامه‌ها هست.", "AvaType {VERSION} is installed in {} and is among your applications.", bin().display()));
            if !quiet && !start(Command::new(bin())) { return 1 }
            0
        }
        Err(e) => {
            let text = tf!("نصب انجام نشد.\n\n{e}", "The installation failed.\n\n{e}");
            eprintln!("{text}");
            // the old version was closed for this: bring it back
            if after_update && bin().exists() { start(Command::new(bin())); }
            1
        }
    }
}

pub fn uninstall() -> i32 {
    close_running();
    for f in [startup(), entry(), icon(), bin()] { let _ = std::fs::remove_file(f); }
    let _ = std::fs::remove_dir_all(home("XDG_CACHE_HOME", ".cache").join("avatype"));
    refresh();
    println!("{}", tf!("AvaType حذف شد. تنظیمات و واژه‌نامه در {} مانده‌اند.", "AvaType is removed. Your settings and word list are still in {}.", crate::config::dir().display()));
    if bin().exists() { eprintln!("{}", t!("فایل برنامه حذف نشد.", "The program file could not be removed.")); return 1 }
    0
}

#[cfg(test)]
mod tests {
    #[test]
    fn paths_in_desktop_files() {
        let q = |s: &str| super::quoted(std::path::Path::new(s));
        assert_eq!(q("/home/a b/avatype"), "\"/home/a b/avatype\"");
        assert_eq!(q("/x$y%z"), "\"/x\\\\$y%%z\"");
    }
}
