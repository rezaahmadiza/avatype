#![windows_subsystem = "windows"]
//! AvaType: a floating microphone button that types what you say into the focused text field.
mod about;
mod asr;
mod audio;
mod bubble;
mod config;
mod draw;
mod font;
mod lang;
mod live;
mod media;
mod menu;
mod ogg;
mod panel;
mod settings;
mod setup;
mod text;
mod update;
mod win;

use asr::{Lang, Msg as Asr, Outcome};
use bubble::Bubble;
use config::Config;
use lang::{t, tf};
use draw::Look;
use std::cell::RefCell;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}, mpsc::{Sender, channel}};
use std::time::{Duration, Instant};
use win::*;

const TITLE: &str = "AvaType";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const HKCU: H = 0x8000_0001u32 as i32 as isize as H;
const WM_OUTCOME: u32 = 0x8001;
const ANIMATE: usize = 1;
const FLASH: usize = 2;
const NOTE: usize = 3;
const CHECK: usize = 4;
/// Milliseconds until an automatic check that failed is made again, for example when the internet was not connected yet.
const RETRY: u32 = 5 * 60 * 1000;
const WM_TRAY: u32 = 0x8002;
/// Sent by a second start of the program.
const WM_SETTINGS: u32 = 0x8003;
/// How many dictated texts the menu offers again.
const HISTORY: usize = 15;
/// Name, modifiers (1 alt, 2 ctrl, 4 shift), virtual key.
const HOTKEYS: [(&str, u32, u32); 5] =
    [("Ctrl+Shift+Space", 6, 0x20), ("Ctrl+Alt+Space", 3, 0x20), ("Ctrl+Alt+V", 3, 0x56), ("F8", 0, 0x77), ("F9", 0, 0x78)];

/// What the menu and the settings window show.
#[derive(Clone)]
struct State {
    config: Config,
    history: Vec<String>,
    idle: bool,
    /// Converting files, and how many.
    file: bool,
    files: usize,
    release: Option<String>,
    downloading: bool,
    auto: bool,
}
fn state() -> Option<State> {
    let auto = autostart();
    app(|a| State { config: a.config.clone(), history: a.history.clone(), idle: a.idle(), file: a.look == Look::File, files: a.files,
        release: a.release.as_ref().map(|r| r.version.clone()), downloading: a.downloading, auto })
}

struct App {
    hwnd: H,
    asr: Sender<Asr>,
    look: Look,
    stop: Arc<AtomicBool>,
    input: Option<PathBuf>,
    config: Config,
    /// The latest texts, newest first; only in memory.
    history: Vec<String>,
    files: usize,
    /// A newer version, whether it is being downloaded, and its installer once it is here.
    release: Option<update::Release>,
    downloading: bool,
    installer: Option<PathBuf>,
    bubble: Bubble,
    /// Stops the file being converted.
    cancel: Arc<AtomicBool>,
    born: Instant,
    started: Instant,
    level: f32,
    /// Cursor and window position when the button went down, and whether it has moved since.
    drag: Option<(Point, Point, bool)>,
}
/// The message Explorer sends when the taskbar is made anew.
static TASKBAR: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

/// Runs `f` on the app; never hold this across a call that pumps messages (menus, message boxes).
fn app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

/// `--debug`: keeps the last recording and a log of the results next to the settings.
fn save_debug(pcm: &[f32], line: &str) {
    use std::io::Write;
    let dir = config::dir().join("debug");
    let _ = std::fs::create_dir_all(&dir);
    let _ = audio::write_wav(&dir.join("last.wav"), pcm);
    if let Ok(mut f) = std::fs::File::options().create(true).append(true).open(dir.join("log.txt")) { let _ = writeln!(f, "{line}"); }
}

impl App {
    fn size(&self) -> i32 { unsafe { 64 * GetDpiForWindow(self.hwnd).max(96) as i32 / 96 } }

    fn origin(&self) -> Point {
        let mut r = Rect::default();
        unsafe { GetWindowRect(self.hwnd, &mut r) };
        Point { x: r.l, y: r.t }
    }

    fn save(&mut self) {
        let at = self.origin();
        self.config.at = Some((at.x, at.y));
        self.config.save();
    }

    fn idle(&self) -> bool { matches!(self.look, Look::Idle | Look::Nothing) }

    /// Adds, updates or removes the icon beside the clock.
    fn tray(&self, action: u32) {
        let mut tip = [0; 128];
        for (a, b) in tip.iter_mut().zip(format!("{TITLE}: {}", HOTKEYS[self.config.hotkey].0).encode_utf16().take(127)) { *a = b }
        unsafe {
            let mut d: NotifyIcon = std::mem::zeroed();
            (d.size, d.hwnd, d.id, d.flags, d.message, d.tip) = (size_of::<NotifyIcon>() as u32, self.hwnd, 1, 7, WM_TRAY, tip);
            d.icon = LoadIconW(GetModuleHandleW(null()), 1 as *const u16);
            Shell_NotifyIconW(action, &d);
        }
    }

    /// Tells of a new version beside the clock, without taking the focus.
    fn announce(&self, version: &str) {
        unsafe {
            let mut d: NotifyIcon = std::mem::zeroed();
            (d.size, d.hwnd, d.id, d.flags, d.info_flags) = (size_of::<NotifyIcon>() as u32, self.hwnd, 1, 0x10, 1);
            for (a, b) in d.info.iter_mut().zip(tf!("نسخهٔ {version} آماده است. برای به‌روزرسانی کلیک کنید.", "Version {version} is ready. Click to update.").encode_utf16().take(255)) { *a = b }
            for (a, b) in d.info_title.iter_mut().zip(TITLE.encode_utf16()) { *a = b }
            Shell_NotifyIconW(1, &d);
        }
    }

    /// Looks for a new version in the background.
    fn check_update(&self, asked: bool) {
        let h = self.hwnd as usize;
        std::thread::spawn(move || report(h, Outcome::Update(update::check(), asked)));
    }

    /// Hands over to the installer of the new version, which closes this one. Not in the middle of a dictation.
    fn install_update(&mut self) {
        if !self.idle() { return }
        if let Some(p) = self.installer.take() { let _ = std::process::Command::new(p).arg("--update").spawn(); }
    }

    /// A hidden button still shows while it works.
    fn show_button(&self) { unsafe { ShowWindow(self.hwnd, if self.config.hidden && self.look == Look::Idle { 0 } else { 4 }) }; }

    /// A short message over the button.
    fn note(&mut self, text: &str) {
        self.bubble.show(self.hwnd, text);
        unsafe { SetTimer(self.hwnd, NOTE, 1500, null_mut()) };
    }

    fn paint(&mut self) {
        let n = self.size();
        if self.look == Look::File {
            let done = asr::PROGRESS.load(Relaxed);
            self.level = done as f32 / 1000.0;
            self.bubble.show(self.hwnd, &match self.files {
                1 => tf!("تبدیل فایل به متن: {}٪", "Turning the file into text: {}%", done / 10),
                n => tf!("تبدیل فایل {} از {n}: {}٪", "File {} of {n}: {}%", asr::FILE.load(Relaxed).max(1), done / 10),
            });
            settings::refresh();
        } else {
            let target = audio::LEVEL.load(Relaxed) as f32 / 1000.0;
            self.level += (target - self.level) * 0.4;
        }
        unsafe {
            let info = BitmapInfo { size: 40, w: n, h: -n, planes: 1, bits: 32, compression: 0, image: 0, xppm: 0, yppm: 0, used: 0, important: 0, colors: 0 };
            let dc = CreateCompatibleDC(null_mut());
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &info, 0, &mut bits, null_mut(), 0);
            if !bmp.is_null() {
                let px = std::slice::from_raw_parts_mut(bits, (n * n) as usize);
                draw::render(px, n as usize, self.look, self.born.elapsed().as_secs_f32(), self.level);
                let old = SelectObject(dc, bmp);
                let blend = 0x01FF_0000u32; // AC_SRC_OVER, opaque, per-pixel alpha
                UpdateLayeredWindow(self.hwnd, null_mut(), null(), &Point { x: n, y: n }, dc, &Point::default(), 0, &blend, 2);
                SelectObject(dc, old);
                DeleteObject(bmp);
            }
            DeleteDC(dc);
        }
    }

    fn set(&mut self, look: Look) {
        self.look = look;
        unsafe {
            KillTimer(self.hwnd, FLASH);
            match look {
                Look::Recording | Look::Processing | Look::File => { SetTimer(self.hwnd, ANIMATE, 40, null_mut()); }
                _ => { KillTimer(self.hwnd, ANIMATE); self.bubble.hide(); }
            }
            if look == Look::Nothing { SetTimer(self.hwnd, FLASH, 1200, null_mut()); }
            SetWindowPos(self.hwnd, -1isize as H, 0, 0, 0, 0, 0x13); // stay above other topmost windows
        }
        self.paint();
        self.show_button();
        settings::refresh();
    }

    /// The click / hotkey.
    fn toggle(&mut self) {
        match self.look {
            // the second half of a double click must not end what the first began
            Look::Recording if self.started.elapsed() < Duration::from_millis(600) => {}
            Look::Recording => {
                self.stop.store(true, Relaxed);
                self.set(Look::Processing);
            }
            Look::Processing | Look::File => {}
            Look::Idle | Look::Nothing => {
                let stop = Arc::new(AtomicBool::new(false));
                self.stop = stop.clone();
                self.started = Instant::now();
                let (tx, input, hwnd) = (self.asr.clone(), self.input.clone(), self.hwnd as usize);
                let mic = self.config.mic.clone();
                let _ = tx.send(Asr::Start { live: self.config.live, rules: self.config.rules });
                std::thread::spawn(move || {
                    let r = match input {
                        Some(p) => audio::play(&p, &stop, &tx),
                        None => audio::record(&mic, &stop, &tx),
                    };
                    let _ = tx.send(if r.is_ok() { Asr::Finish } else { Asr::Abort });
                    if let Err(e) = r { report(hwnd, Outcome::Error(e)) }
                });
                self.set(Look::Recording);
            }
        }
    }

    fn convert(&mut self, files: Vec<PathBuf>) {
        if !self.idle() || files.is_empty() { return } // a recording began while the dialog was open
        self.cancel = Default::default();
        self.files = files.len();
        asr::PROGRESS.store(0, Relaxed);
        asr::FILE.store(1, Relaxed);
        let _ = self.asr.send(Asr::Files { files, srt: self.config.srt, rules: self.config.rules, cancel: self.cancel.clone() });
        self.set(Look::File);
    }

    /// Moves the button fully inside the nearest screen.
    fn keep_on_screen(&mut self) {
        let (p, n) = (self.origin(), self.size());
        let r = Rect { l: p.x, t: p.y, r: p.x + n, b: p.y + n };
        let mut mi = MonitorInfo { size: size_of::<MonitorInfo>() as u32, monitor: r, work: r, flags: 0 };
        unsafe {
            if GetMonitorInfoW(MonitorFromRect(&r, 2), &mut mi) == 0 { return }
            let x = p.x.min(mi.work.r - n).max(mi.work.l);
            let y = p.y.min(mi.work.b - n).max(mi.work.t);
            SetWindowPos(self.hwnd, null_mut(), x, y, 0, 0, 0x15);
        }
    }
}

fn report(hwnd: usize, o: Outcome) {
    unsafe { PostMessageW(hwnd as H, WM_OUTCOME, 0, Box::into_raw(Box::new(o)) as isize) };
}

fn message(hwnd: H, text: &str) {
    if !panel::busy() {
        panel::show(TITLE, &[panel::Item::Title(TITLE), panel::Item::Text(&panel::breakable(text))], &[t!("بستن", "Close")]);
        return;
    }
    // warning icon, topmost, right-to-left for Persian
    unsafe { MessageBoxW(hwnd, wide(text).as_ptr(), wide(TITLE).as_ptr(), 0x0004_0030 | if lang::english() { 0 } else { 0x0018_0000 }) };
}

fn set_hotkey(hwnd: H, k: usize) -> bool {
    let (_, mods, vk) = HOTKEYS[k];
    unsafe {
        UnregisterHotKey(hwnd, 1);
        RegisterHotKey(hwnd, 1, mods | 0x4000, vk) != 0 // no auto-repeat
    }
}

/// Types `text` into the focused control as Unicode key events: any keyboard layout, clipboard untouched.
fn type_text(text: &str) {
    // the hotkey's own modifiers would turn letters into shortcuts: wait until they are up
    let until = Instant::now() + Duration::from_secs(3);
    while [0x10, 0x11, 0x12, 0x5B, 0x5C].iter().any(|&k| unsafe { GetAsyncKeyState(k) } < 0) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(15));
    }
    let key = |vk: u16, scan: u16, flags: u32| KeyInput { ty: 1, pad: 0, vk, scan, flags, time: 0, extra: 0, tail: [0; 2] };
    for ch in text.chars() {
        let mut keys = Vec::with_capacity(4);
        let mut buf = [0; 2];
        if ch == '\n' {
            // Shift+Enter: a new line everywhere, where Enter alone would send a chat message
            keys = vec![key(0x10, 0x2A, 0), key(0x0D, 0x1C, 0), key(0x0D, 0x1C, 2), key(0x10, 0x2A, 2)];
        }
        for up in if ch == '\n' { [].iter() } else { [0, 2].iter() } {
            for &mut u in ch.encode_utf16(&mut buf) {
                keys.push(key(0, u, 4 | up));
            }
        }
        unsafe { SendInput(keys.len() as u32, keys.as_ptr(), 40) };
        std::thread::sleep(Duration::from_millis(1)); // some apps lose keys that come all at once
    }
}

/// The command Windows runs at sign-in, if any.
fn autostart_path(name: &str) -> Option<String> {
    let (mut b, mut n) = ([0u16; 1024], 2048u32);
    let r = unsafe { RegGetValueW(HKCU, wide(RUN_KEY).as_ptr(), wide(name).as_ptr(), 2, null_mut(), b.as_mut_ptr().cast(), &mut n) };
    (r == 0).then(|| String::from_utf16_lossy(b.split(|&c| c == 0).next().unwrap_or(&[])))
}
fn autostart() -> bool { autostart_path(TITLE).is_some() }
fn remove_autostart(name: &str) { unsafe { RegDeleteKeyValueW(HKCU, wide(RUN_KEY).as_ptr(), wide(name).as_ptr()) }; }
fn set_autostart(on: bool, exe: &std::path::Path) {
    let (key, name) = (wide(RUN_KEY), wide(TITLE));
    unsafe {
        if on {
            let v = wide(&format!("\"{}\"", exe.display()));
            RegSetKeyValueW(HKCU, key.as_ptr(), name.as_ptr(), 1, v.as_ptr().cast(), v.len() as u32 * 2);
        } else {
            RegDeleteKeyValueW(HKCU, key.as_ptr(), name.as_ptr());
        }
    }
}

/// Opens a file or folder in its program.
fn open(p: &std::path::Path) { unsafe { ShellExecuteW(null_mut(), null(), wide(&p.to_string_lossy()).as_ptr(), null(), null(), 1) }; }
/// Shows a file selected in its folder.
fn reveal(p: &std::path::Path) {
    unsafe { ShellExecuteW(null_mut(), null(), wide("explorer.exe").as_ptr(), wide(&format!("/select,\"{}\"", p.display())).as_ptr(), null(), 1) };
}

fn copy(hwnd: H, text: &str) -> bool {
    let w = wide(&text.trim().replace('\n', "\r\n"));
    unsafe {
        if OpenClipboard(hwnd) == 0 { return false }
        EmptyClipboard();
        let m = GlobalAlloc(2, w.len() * 2);
        let p = GlobalLock(m);
        let ok = !p.is_null() && {
            std::ptr::copy_nonoverlapping(w.as_ptr(), p.cast(), w.len());
            GlobalUnlock(m);
            !SetClipboardData(13, m).is_null() // Windows owns the memory now
        };
        CloseClipboard();
        ok
    }
}

/// Opens the user's word list, with instructions if it is new.
fn edit_words() {
    let p = asr::vocab_path();
    if !p.exists() {
        let _ = std::fs::create_dir_all(config::dir());
        let _ = std::fs::write(&p, t!("# واژه‌نامهٔ AvaType. بعد از ذخیره، از ضبط بعدی اعمال می‌شود.\r\n#\r\n# هر خط یک اسم یا اصطلاح، تا بهتر تشخیص داده شود (تا ۶۴ خط):\r\n# پاستور\r\n#\r\n# یا یک جایگزینی، برای چیزی که همیشه اشتباه نوشته می‌شود:\r\n# کلود کد => Claude Code\r\n\r\n", "# The word list of AvaType. After saving, it is used from the next recording.\r\n#\r\n# One name or term per line, to be recognized better (up to 64 lines):\r\n# AvaType\r\n#\r\n# Or a replacement, for what is always written wrong:\r\n# cloud code => Claude Code\r\n\r\n"));
    }
    unsafe { ShellExecuteW(null_mut(), null(), wide("notepad.exe").as_ptr(), wide(&format!("\"{}\"", p.display())).as_ptr(), null(), 1) };
}

/// Offers the new version.
fn offer_update(hwnd: H) {
    let Some(r) = app(|a| a.release.clone().filter(|_| !a.downloading)).flatten() else { return };
    let (answer, _) = panel::show(t!("به‌روزرسانی", "Update"), &[
        panel::Item::Title(&tf!("نسخهٔ {} آماده است", "Version {} is ready", r.version)),
        panel::Item::Text(&tf!("نسخهٔ فعلی شما {} است. نسخهٔ جدید دانلود و نصب می‌شود و برنامه دوباره باز می‌شود. تنظیمات و واژه‌نامه حفظ می‌شوند.", "You have version {}. The new version is downloaded and installed, and the program starts again. Your settings and word list are kept.", about::VERSION)),
        panel::Item::Link(t!("تغییرات این نسخه:", "What is new:"), &format!("{}/releases/tag/v{}", update::PROJECT, r.version)),
    ], &[t!("به‌روزرسانی", "Update"), t!("بعداً", "Later")]);
    if answer != 1 { return }
    app(|a| a.downloading = true);
    let h = hwnd as usize;
    std::thread::spawn(move || {
        let r = update::download(&r, &|p| report(h, Outcome::Downloading(p)));
        report(h, Outcome::Downloaded(r));
    });
}

/// Asks for audio files.
fn pick_files(hwnd: H) -> Vec<PathBuf> {
    let filter = wide("Audio / Video\0*.mp3;*.m4a;*.aac;*.wav;*.wma;*.flac;*.ogg;*.oga;*.opus;*.amr;*.3gp;*.mp4;*.mov;*.mkv;*.webm;*.wmv;*.avi\0All files\0*.*\0");
    let caption = wide(t!("انتخاب فایل صوتی", "Choose audio files"));
    let mut file = vec![0u16; 65536];
    unsafe {
        let mut o: OpenFileName = std::mem::zeroed();
        o.size = size_of::<OpenFileName>() as u32;
        o.owner = hwnd;
        o.filter = filter.as_ptr();
        o.file = file.as_mut_ptr();
        o.max_file = file.len() as u32;
        o.caption = caption.as_ptr();
        o.flags = 0x0008_1A0C; // several files, explorer style, path and file must exist, no read-only box, keep the current folder
        if GetOpenFileNameW(&mut o) == 0 { return Vec::new() }
    }
    use std::os::windows::ffi::OsStringExt;
    // one path, or a folder and then names in it
    let mut parts: Vec<PathBuf> = file.split(|&c| c == 0).take_while(|s| !s.is_empty()).map(|s| std::ffi::OsString::from_wide(s).into()).collect();
    if parts.len() < 2 { return parts }
    let folder = parts.remove(0);
    parts.iter().map(|p| folder.join(p)).collect()
}

fn menu(hwnd: H) {
    let Some(State { config: c, history, idle, file, release, downloading, auto, .. }) = state() else { return };
    let mics = audio::microphones();
    let cmd = unsafe {
        let (m, speech, typing, mic, files, recent, program, keys, ui) = (menu::new(), menu::new(), menu::new(), menu::new(), menu::new(), menu::new(), menu::new(), menu::new(), menu::new());
        use menu::{add, line, sub};
        add(m, 27, t!("تنظیمات...", "Settings..."), false, true);
        line(m);

        add(speech, 1, "فارسی", c.lang == Lang::Fa, idle);
        add(speech, 2, "English", c.lang == Lang::En, idle);
        sub(m, speech, t!("زبان گفتار", "Spoken language"));

        add(typing, 5, t!("تایپ همزمان با حرف زدن", "Type while I speak"), c.live, idle);
        add(typing, 8, t!("فرمان‌های صوتی (نقطه، ویرگول، خط بعد)", "Voice commands (comma, full stop, new line)"), c.rules.commands, idle);
        add(typing, 9, t!("اصلاح خودکار (نیم‌فاصله، عددها)", "Automatic corrections (Persian text)"), c.rules.fix, idle);
        line(typing);
        add(mic, 200, t!("پیش‌فرض ویندوز", "Windows default"), !mics.contains(&c.mic), idle);
        for (i, name) in mics.iter().enumerate() { add(mic, 201 + i, name, *name == c.mic, idle) }
        sub(typing, mic, t!("میکروفون", "Microphone"));
        add(typing, 20, t!("واژه‌نامه...", "Word list..."), false, true);
        sub(m, typing, t!("تایپ صوتی", "Dictation"));

        add(files, 6, t!("انتخاب فایل...", "Choose files..."), false, idle);
        add(files, 21, t!("ساخت زیرنویس (SRT)", "Make subtitles (SRT)"), c.srt, idle);
        if file { DestroyMenu(files); add(m, 7, t!("لغو تبدیل فایل", "Cancel the file"), false, true) } else { sub(m, files, t!("تبدیل فایل صوتی", "Audio file to text")) }

        for (i, t) in history.iter().enumerate() {
            let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
            let short: String = t.chars().take(60).collect();
            add(recent, 100 + i, &if short.len() < t.len() { format!("{short}...") } else { short }, false, true);
        }
        if history.is_empty() { add(recent, 0, t!("هنوز متنی نیست", "No text yet"), false, false) }
        sub(m, recent, t!("متن‌های اخیر", "Recent texts"));

        for (i, k) in HOTKEYS.iter().enumerate() { add(keys, 10 + i, k.0, i == c.hotkey, true) }
        sub(program, keys, t!("کلید میانبر", "Shortcut"));
        add(ui, 28, "فارسی", !c.english, true);
        add(ui, 29, "English", c.english, true);
        sub(program, ui, if c.english { "Interface language (زبان برنامه)" } else { "زبان برنامه (Language)" });
        line(program);
        add(program, 22, t!("پنهان کردن دکمه", "Hide the button"), c.hidden, true);
        add(program, 3, t!("اجرا هنگام روشن شدن ویندوز", "Start with Windows"), auto, true);
        line(program);
        if downloading || release.is_none() {
            add(program, 24, if downloading { t!("در حال دانلود نسخهٔ جدید...", "Downloading the new version...") } else { t!("بررسی به‌روزرسانی", "Check for updates") }, false, !downloading);
        }
        add(program, 25, t!("بررسی خودکار به‌روزرسانی", "Check for updates automatically"), c.update, true);
        line(program);
        add(program, 23, t!("درباره من", "About"), false, true);
        sub(m, program, t!("برنامه", "Program"));

        line(m);
        if let (Some(v), false) = (&release, downloading) { add(m, 26, &tf!("به‌روزرسانی به نسخهٔ {v}...", "Update to version {v}..."), false, true) }
        add(m, 4, t!("خروج", "Exit"), false, true);
        let mut p = Point::default();
        GetCursorPos(&mut p);
        // a menu needs the focus to close properly: borrow it, then hand it back to the user's text field
        let before = GetForegroundWindow();
        SetForegroundWindow(hwnd);
        let cmd = menu::track(m, if c.english { 0 } else { 0x8000 }, p, hwnd); // mirrored for right-to-left
        if !before.is_null() { SetForegroundWindow(before); }
        cmd
    };
    command(hwnd, cmd, &history, &mics);
    settings::refresh();
}

/// Does what was chosen in the menu or the settings; `history` and `mics` as they were shown. False: it failed.
fn command(hwnd: H, cmd: usize, history: &[String], mics: &[String]) -> bool {
    let mut done = true;
    let change = |f: &dyn Fn(&mut Config)| { app(|a| { f(&mut a.config); a.save() }); };
    match cmd {
        // a dictation may have begun by hotkey while the menu was open: the recognizer takes a new language after it
        1 | 2 => {
            let l = if cmd == 1 { Lang::Fa } else { Lang::En };
            app(|a| if l != a.config.lang && a.idle() {
                a.config.lang = l;
                let _ = a.asr.send(Asr::Load(l));
                a.save();
            });
        }
        3 => if let Ok(exe) = std::env::current_exe() { set_autostart(!autostart(), &exe) },
        4 => unsafe { DestroyWindow(hwnd); },
        5 => change(&|c| c.live = !c.live),
        6 => { let files = pick_files(hwnd); app(|a| a.convert(files)); }
        7 => { app(|a| a.cancel.store(true, Relaxed)); }
        8 => change(&|c| c.rules.commands = !c.rules.commands),
        9 => change(&|c| c.rules.fix = !c.rules.fix),
        20 => edit_words(),
        21 => change(&|c| c.srt = !c.srt),
        22 => hide_or_show(),
        23 => about::about(),
        24 => { app(|a| { if a.idle() { a.note(t!("در حال بررسی...", "Checking...")) } a.check_update(true) }); }
        25 => change(&|c| c.update = !c.update),
        26 => offer_update(hwnd),
        27 => settings::show(hwnd),
        28 | 29 => {
            lang::set(cmd == 29);
            change(&|c| c.english = cmd == 29);
            settings::rename();
        }
        100..200 => if let Some(t) = history.get(cmd - 100) {
            let ok = copy(hwnd, t);
            done = ok;
            app(|a| if a.idle() { a.note(if ok { t!("کپی شد", "Copied") } else { t!("کپی نشد", "Not copied") }) });
        },
        200.. => change(&|c| c.mic = if cmd == 200 { String::new() } else { mics[cmd - 201].clone() }),
        10..20 => {
            if set_hotkey(hwnd, cmd - 10) {
                change(&|c| c.hotkey = cmd - 10);
                app(|a| a.tray(1));
            } else {
                done = false;
                app(|a| set_hotkey(hwnd, a.config.hotkey));
                message(hwnd, &tf!("کلید {} را برنامهٔ دیگری گرفته است. کلید دیگری انتخاب کنید.", "Another program uses {}. Choose another shortcut.", HOTKEYS[cmd - 10].0));
            }
        }
        _ => {}
    }
    done
}

fn hide_or_show() {
    app(|a| {
        a.config.hidden = !a.config.hidden;
        a.save();
        a.show_button();
    });
}

fn dropped(d: H) -> Vec<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    unsafe {
        let files = (0..DragQueryFileW(d, u32::MAX, null_mut(), 0)).map(|i| {
            let mut s = vec![0u16; DragQueryFileW(d, i, null_mut(), 0) as usize + 1];
            let n = DragQueryFileW(d, i, s.as_mut_ptr(), s.len() as u32) as usize;
            PathBuf::from(std::ffi::OsString::from_wide(&s[..n]))
        }).filter(|p| p.is_file()).collect();
        DragFinish(d);
        files
    }
}

unsafe extern "system" fn wndproc(h: H, m: u32, w: usize, l: isize) -> isize {
    unsafe {
        let cursor = || { let mut p = Point::default(); GetCursorPos(&mut p); p };
        if menu::message(h, m, l) { return 1 }
        match m {
            0x0021 => return 3, // WM_MOUSEACTIVATE: MA_NOACTIVATE, the text field keeps the focus
            0x0201 | 0x0203 => { // left button down
                SetCapture(h);
                app(|a| a.drag = Some((cursor(), a.origin(), false)));
            }
            0x0200 => { // mouse move
                app(|a| if let Some((c0, w0, moved)) = &mut a.drag {
                    let c = cursor();
                    let (dx, dy) = (c.x - c0.x, c.y - c0.y);
                    *moved |= dx.abs().max(dy.abs()) > 5;
                    if *moved { SetWindowPos(h, null_mut(), w0.x + dx, w0.y + dy, 0, 0, 0x15); }
                });
            }
            0x0202 => { // left button up
                ReleaseCapture();
                app(|a| match a.drag.take() {
                    Some((_, _, true)) => { a.keep_on_screen(); a.save() }
                    Some(_) => a.toggle(),
                    None => {}
                });
            }
            0x0205 => menu(h), // right button up
            0x0233 => { let files = dropped(w as H); app(|a| a.convert(files)); } // WM_DROPFILES
            WM_SETTINGS => settings::show(h),
            WM_TRAY => match l as u32 { 0x0202 => { hide_or_show(); settings::refresh() } 0x0405 => offer_update(h), // the notice clicked
                0x0205 => menu(h), _ => {} },
            0x0312 => { app(App::toggle); } // WM_HOTKEY
            0x0113 => { app(|a| match w {
                FLASH => a.set(Look::Idle),
                CHECK => {
                    SetTimer(h, CHECK, 24 * 3600 * 1000, null_mut());
                    if a.config.update { a.check_update(false) }
                }
                NOTE => {
                    KillTimer(h, NOTE);
                    if a.idle() { a.bubble.hide() }
                }
                _ => a.paint(),
            }); } // WM_TIMER
            0x007E | 0x02E0 => { app(|a| { a.paint(); a.keep_on_screen() }); } // display or DPI changed
            WM_OUTCOME => {
                let o = *Box::from_raw(l as *mut Outcome);
                if let Outcome::Heard(s) = &o {
                    app(|a| if matches!(a.look, Look::Recording | Look::Processing) { a.bubble.show(h, s) });
                    return 0;
                }
                match o {
                    Outcome::Update(r, asked) => {
                        match r {
                            Ok(Some(r)) => {
                                let v = r.version.clone();
                                app(|a| a.release = Some(r));
                                if asked { offer_update(h) } else { app(|a| a.announce(&v)); }
                            }
                            Err(_) if !asked => { SetTimer(h, CHECK, RETRY, null_mut()); }
                            _ if !asked => {}
                            Ok(None) => { panel::show(t!("به‌روزرسانی", "Update"), &[panel::Item::Title(t!("برنامه به‌روز است", "You are up to date")), panel::Item::Text(&tf!("آخرین نسخه ({}) را دارید.", "You have the latest version ({}).", about::VERSION))], &[t!("بستن", "Close")]); }
                            Err(e) => message(h, &e),
                        }
                        settings::refresh();
                        return 0;
                    }
                    Outcome::Downloading(p) => {
                        app(|a| if a.idle() { a.note(&tf!("دانلود نسخهٔ جدید: {p}٪", "Downloading the new version: {p}%")) });
                        return 0;
                    }
                    Outcome::Downloaded(r) => {
                        app(|a| a.downloading = false);
                        settings::refresh();
                        match r {
                            Ok(p) => { app(|a| { a.installer = Some(p); a.install_update() }); }
                            Err(e) => message(h, &e),
                        }
                        return 0;
                    }
                    _ => {}
                }
                app(|a| a.set(if matches!(o, Outcome::Nothing) { Look::Nothing } else { Look::Idle }));
                match o {
                    Outcome::Error(e) => message(h, &e),
                    Outcome::Typed(s) => { app(|a| { a.history.insert(0, s); a.history.truncate(HISTORY) }); settings::refresh() }
                    Outcome::Files(saved, errors) => {
                        match &saved[..] {
                            [] => {}
                            [one] if one.extension().is_some_and(|e| e == "srt") => reveal(one), // with the text beside it
                            [one] => open(one),
                            [first, ..] => open(first.parent().unwrap_or(first)), // several: their folder
                        }
                        if !errors.is_empty() { message(h, &errors.join("\n\n")) }
                    }
                    _ => {}
                }
                app(App::install_update); // one that waited for this to end
            }
            0x0002 => { app(|a| a.tray(2)); PostQuitMessage(0) }
            _ if m == TASKBAR.load(Relaxed) && m != 0 => { app(|a| a.tray(0)); } // Explorer restarted
            _ => return DefWindowProcW(h, m, w, l),
        }
        0
    }
}

/// `--transcribe audio fa|en out.txt [live|srt]`: no window, for checking the recognizer. `live`: as realtime dictation
/// would type it, with the audio second at which each part comes.
fn transcribe_file(a: &[String]) -> Result<(), String> {
    let [file, lang, out, rest @ ..] = a else { return Err("usage: --transcribe audio fa|en out.txt [live|srt]".into()) };
    let pcm = media::read(file.as_ref(), &AtomicBool::new(false))?;
    let lang = Lang::parse(lang);
    let m = asr::load(lang)?;
    let secs = pcm.len() as f32 / 16000.0;
    let t = Instant::now();
    let mode = rest.first().map_or("", |s| s.as_str());
    let (vocab, rules) = (asr::vocab(), text::Rules { commands: mode == "live", fix: true });
    let text = if mode == "live" {
        let (tx, rx) = channel();
        let sent = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let (count, log) = (sent.clone(), RefCell::new(String::new()));
        std::thread::spawn(move || {
            for c in pcm.chunks(800) { // at the speed of a microphone
                std::thread::sleep(Duration::from_millis(50));
                let _ = tx.send(Asr::Audio(c.to_vec()));
                count.fetch_add(1, Relaxed);
            }
            let _ = tx.send(Asr::Finish);
        });
        let typed = |s: &str| log.borrow_mut().push_str(&format!("{:5.1}s  {s}\n", sent.load(Relaxed) as f32 * 0.05));
        let all = asr::listen(&m, lang, (rules, &vocab), &rx, &mut false, &mut None, &typed, &|_| {})?;
        format!("{}{}", log.borrow(), all.unwrap_or_default())
    } else {
        let (text, words) = asr::transcribe(&m, lang, pcm, &vocab, true, None)?;
        if mode == "srt" { text::srt(&words, rules, &vocab) } else { text::format(&text, rules, &vocab) }
    };
    std::fs::write(out, format!("{text}\n[audio {secs:.1}s, took {:.2?}]\n", t.elapsed())).map_err(|e| e.to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--transcribe") {
        if let Err(e) = transcribe_file(&args[1..]) { eprintln!("{e}"); std::process::exit(1) }
        return;
    }
    let has = |s: &str| args.iter().any(|a| a == s);
    let _ = Config::load(); // for the language of the installer's windows
    if has("--update") {
        unsafe { SetProcessDpiAwarenessContext(-4) };
        std::process::exit(setup::update());
    }
    if has("--uninstall") || has("--install") || (args.is_empty() && setup::is_setup()) {
        unsafe { SetProcessDpiAwarenessContext(-4) };
        std::process::exit(if has("--uninstall") { setup::uninstall(has("--quiet")) } else { setup::install(has("--quiet")) });
    }
    let debug = args.iter().any(|a| a == "--debug");
    let input = args.iter().position(|a| a == "--input").and_then(|i| args.get(i + 1)).map(PathBuf::from);
    unsafe {
        CreateMutexW(null_mut(), 0, wide("Local\\AvaType.single").as_ptr());
        if GetLastError() == 183 { // already running: show its settings
            AllowSetForegroundWindow(u32::MAX);
            PostMessageW(FindWindowW(wide(TITLE).as_ptr(), wide(TITLE).as_ptr()), WM_SETTINGS, 0, 0);
            return;
        }
        SetProcessDpiAwarenessContext(-4);

        setup::close_running(setup::OLD); // or there would be two buttons, and it would save its settings again
        config::adopt();
        let mut config = Config::load();
        if config.hotkey >= HOTKEYS.len() { config.hotkey = 0 }
        let (lang, hotkey) = (config.lang, config.hotkey);

        let class = wide(TITLE);
        let wc = WndClass { style: 0, proc_: wndproc, cls_extra: 0, wnd_extra: 0, inst: null_mut(), icon: LoadIconW(GetModuleHandleW(null()), 1 as *const u16),
            cursor: LoadCursorW(null_mut(), 32649 as *const u16), brush: null_mut(), menu: null(), name: class.as_ptr() };
        RegisterClassW(&wc);
        // far right / bottom by default: keep_on_screen pulls it into the corner of the main screen
        let (x, y) = config.at.unwrap_or_else(|| {
            let mut mi = MonitorInfo { size: size_of::<MonitorInfo>() as u32, monitor: Rect::default(), work: Rect::default(), flags: 0 };
            GetMonitorInfoW(MonitorFromRect(&Rect { l: 0, t: 0, r: 1, b: 1 }, 1), &mut mi);
            (mi.work.r - 140, mi.work.b - 140)
        });
        // layered, topmost, tool window (no taskbar button), never activated, takes dropped files
        let hwnd = CreateWindowExW(0x0808_0098, class.as_ptr(), class.as_ptr(), 0x8000_0000, x, y, 64, 64, null_mut(), null_mut(), null_mut(), null_mut());
        if hwnd.is_null() { return message(null_mut(), t!("پنجرهٔ برنامه ساخته نشد.", "The program's window could not be created.")) }

        let (tx, rx) = channel();
        let h = hwnd as usize;
        std::thread::spawn(move || asr::run(rx, debug, type_text, move |o| report(h, o)));
        let _ = tx.send(Asr::Load(lang)); // recordings made meanwhile wait in the queue
        APP.with(|a| *a.borrow_mut() = Some(App {
            hwnd, asr: tx, look: Look::Idle, stop: Default::default(), input, config, history: Vec::new(), files: 0, release: None, downloading: false, installer: None, bubble: Bubble::new(), cancel: Default::default(), born: Instant::now(), started: Instant::now(), level: 0.0, drag: None,
        }));
        TASKBAR.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), Relaxed);
        app(|a| { a.paint(); a.keep_on_screen(); a.show_button(); a.tray(0) });
        update::clean();
        SetTimer(hwnd, CHECK, 20_000, null_mut());
        if !set_hotkey(hwnd, hotkey) {
            message(hwnd, &tf!("کلید {} را برنامهٔ دیگری گرفته است. با راست‌کلیک روی دکمه، کلید دیگری انتخاب کنید.", "Another program uses {}. Right-click the button to choose another shortcut.", HOTKEYS[hotkey].0));
        }
        let mut msg: Msg = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 { DispatchMessageW(&msg); }
    }
}
