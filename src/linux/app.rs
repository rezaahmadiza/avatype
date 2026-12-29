//! The floating button, what it does, and the start of the program.
use super::bubble::{Bubble, floating};
use super::ffi::*;
use super::tray::Tray;
use super::{ID, c, home, icon_png, keys, menu, panel, portal, settings, setup, typing, wayland};
use crate::asr::{self, Lang, Msg as Asr, Outcome};
use crate::config::Config;
use crate::draw::Look;
use crate::lang::{self, t, tf};
use crate::shared::{self, HISTORY, HOTKEYS, RETRY, State, TITLE};
use crate::{about, audio, update};
use std::cell::{Cell, RefCell};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::null_mut;
use std::sync::{Arc, OnceLock, atomic::{AtomicBool, Ordering::Relaxed}, mpsc::{Sender, channel}};
use std::time::{Duration, Instant};

const SIZE: i32 = 64;

pub struct App {
    win: H,
    asr: Sender<Asr>,
    look: Look,
    stop: Arc<AtomicBool>,
    input: Option<PathBuf>,
    config: Config,
    /// The latest texts, newest first; only in memory.
    history: Vec<String>,
    files: usize,
    /// A newer version, whether it is being downloaded, and its file once it is here.
    release: Option<update::Release>,
    downloading: bool,
    installer: Option<PathBuf>,
    bubble: Bubble,
    tray: Tray,
    /// Shown once the button is idle again.
    hint: Option<String>,
    /// Stops the file being converted.
    cancel: Arc<AtomicBool>,
    born: Instant,
    started: Instant,
    level: f32,
    /// Where the button is, and is dragged from: the mouse, the button, and whether it has moved since.
    at: (i32, i32),
    drag: Option<((f64, f64), (i32, i32), bool)>,
    animated: bool,
    /// Counts the looks and the notes, so that a timer knows whether it is still meant.
    looks: u32,
    notes: u32,
}
thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static STALE: Cell<bool> = const { Cell::new(false) };
}
static MAIN: OnceLock<std::thread::ThreadId> = OnceLock::new();
pub fn on_main() -> bool { MAIN.get() == Some(&std::thread::current().id()) }

/// Runs `f` on the app; never hold this across a call that waits for the user (questions, file dialogs).
pub fn app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> { APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f))) }

pub fn state() -> Option<State> {
    let auto = setup::autostart();
    app(|a| State { config: a.config.clone(), history: a.history.clone(), idle: a.idle(), file: a.look == Look::File, files: a.files,
        release: a.release.as_ref().map(|r| r.version.clone()), downloading: a.downloading, auto })
}

pub fn scale() -> i32 { app(|a| unsafe { gtk_widget_get_scale_factor(a.win) }).unwrap_or(1).max(1) }

/// The windows and the menu beside the clock show the state anew, once the running call has ended.
pub fn refresh() {
    if STALE.replace(true) { return }
    every(1, || {
        STALE.set(false);
        settings::refresh();
        if let Some(s) = state() {
            thread_local!(static MICS: Vec<String> = audio::microphones());
            let make = || { let mics = MICS.with(Vec::clone); menu::shows(&s.history, &mics); shared::menu(&s, &mics) };
            app(|a| if a.look != Look::File { a.tray.update(make) }); // not at every percent
        }
        false
    });
}

impl App {
    fn save(&mut self) {
        self.config.at = Some(self.at);
        self.config.save();
    }

    fn idle(&self) -> bool { matches!(self.look, Look::Idle | Look::Nothing) }

    /// The free part of the screen the button is on.
    fn area(&self) -> Rect {
        let mut r = Rect::default();
        unsafe { gdk_monitor_get_workarea(gdk_display_get_monitor_at_point(gdk_display_get_default(), self.at.0 + SIZE / 2, self.at.1 + SIZE / 2), &mut r) };
        r
    }

    fn say(&mut self, text: &str) { let area = self.area(); self.bubble.show(Rect { x: self.at.0, y: self.at.1, w: SIZE, h: SIZE }, area, text) }

    /// A short message over the button.
    fn note(&mut self, text: &str, ms: u32) {
        self.say(text);
        self.notes += 1;
        let n = self.notes;
        every(ms, move || { app(|a| if a.notes == n && a.idle() { a.bubble.hide() }); false });
    }

    /// Looks for a new version in the background.
    fn check_update(&self, asked: bool) { std::thread::spawn(move || report(Outcome::Update(update::check(), asked))); }

    /// Hands over to the new version, which closes this one. Not in the middle of a dictation.
    fn install_update(&mut self) {
        if !self.idle() { return }
        if let Some(p) = self.installer.take() {
            let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755));
            let mut c = Command::new(p);
            c.arg("--update");
            if !super::start(c) { later(|| message(t!("به‌روزرسانی انجام نشد.", "The update failed."))) }
        }
    }

    /// A hidden button still shows while it works.
    fn show_button(&self) {
        unsafe {
            if self.config.hidden && self.look == Look::Idle { gtk_widget_hide(self.win) } else {
                gtk_widget_show(self.win);
                gtk_window_move(self.win, self.at.0, self.at.1);
                gdk_window_raise(gtk_widget_get_window(self.win));
            }
        }
    }

    /// Prepares the next picture; true while it moves.
    fn animate(&mut self) -> bool {
        if self.look == Look::File {
            let done = asr::PROGRESS.load(Relaxed);
            self.level = done as f32 / 1000.0;
            self.say(&match self.files {
                1 => tf!("تبدیل فایل به متن: {}٪", "Turning the file into text: {}%", done / 10),
                n => tf!("تبدیل فایل {} از {n}: {}٪", "File {} of {n}: {}%", asr::FILE.load(Relaxed).max(1), done / 10),
            });
            refresh();
        } else {
            let target = audio::LEVEL.load(Relaxed) as f32 / 1000.0;
            self.level += (target - self.level) * 0.4;
        }
        unsafe { gtk_widget_queue_draw(self.win) };
        self.animated = !self.idle();
        self.animated
    }

    fn set(&mut self, look: Look) {
        self.look = look;
        self.looks += 1;
        let n = self.looks;
        if self.idle() {
            self.bubble.hide();
            if let Some(h) = self.hint.take() { self.note(&h, 4000) }
        } else if !self.animated {
            self.animated = true;
            every(40, || app(App::animate).unwrap_or(true));
        }
        if look == Look::Nothing { every(1200, move || { app(|a| if a.looks == n { a.set(Look::Idle) }); false }) }
        unsafe { gtk_widget_queue_draw(self.win) };
        self.show_button();
        refresh();
    }

    /// The click / hotkey.
    pub fn toggle(&mut self) {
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
                let (tx, input, mic) = (self.asr.clone(), self.input.clone(), self.config.mic.clone());
                let _ = tx.send(Asr::Start { live: self.config.live, rules: self.config.rules });
                std::thread::spawn(move || {
                    let r = match input {
                        Some(p) => audio::play(&p, &stop, &tx),
                        None => audio::record(&mic, &stop, &tx),
                    };
                    let _ = tx.send(if r.is_ok() { Asr::Finish } else { Asr::Abort });
                    if let Err(e) = r { report(Outcome::Error(e)) }
                });
                self.set(Look::Recording);
            }
        }
    }

    pub fn convert(&mut self, files: Vec<PathBuf>) {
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
        let r = self.area();
        self.at = (self.at.0.min(r.x + r.w - SIZE).max(r.x), self.at.1.min(r.y + r.h - SIZE).max(r.y));
        unsafe { gtk_window_move(self.win, self.at.0, self.at.1) };
    }

    fn draw(&self, cr: H) {
        unsafe {
            cairo_set_operator(cr, 1); // replace what is there, also where it is transparent
            let s = picture(self.look, SIZE, gtk_widget_get_scale_factor(self.win).max(1), self.born.elapsed().as_secs_f32(), self.level);
            cairo_set_source_surface(cr, s, 0.0, 0.0);
            cairo_paint(cr);
            cairo_surface_destroy(s);
        }
    }
}

fn report(o: Outcome) { later(move || outcome(o)) }

/// What the recognizer or a download has to say.
fn outcome(o: Outcome) {
    match o {
        Outcome::Heard(s) => { app(|a| if matches!(a.look, Look::Recording | Look::Processing) { a.say(&s) }); return }
        Outcome::Update(r, asked) => {
            match r {
                Ok(Some(r)) => {
                    let v = r.version.clone();
                    app(|a| a.release = Some(r));
                    if asked { offer_update() } else {
                        let text = tf!("نسخهٔ {v} آماده است. روی دکمه راست‌کلیک کنید.", "Version {v} is ready. Right-click the button.");
                        std::thread::spawn(move || portal::notify(TITLE, &text));
                    }
                }
                Err(_) if !asked => every(RETRY, || { check_later(); false }),
                _ if !asked => {}
                Ok(None) => { panel::show(t!("به‌روزرسانی", "Update"), &[panel::Item::Title(t!("برنامه به‌روز است", "You are up to date")), panel::Item::Text(&tf!("آخرین نسخه ({}) را دارید.", "You have the latest version ({}).", about::VERSION))], &[t!("بستن", "Close")]); }
                Err(e) => message(&e),
            }
            return refresh();
        }
        Outcome::Downloading(p) => { app(|a| if a.idle() { a.note(&tf!("دانلود نسخهٔ جدید: {p}٪", "Downloading the new version: {p}%"), 1500) }); return }
        Outcome::Downloaded(r) => {
            app(|a| a.downloading = false);
            refresh();
            match r {
                Ok(p) => { app(|a| { a.installer = Some(p); a.install_update() }); }
                Err(e) => message(&e),
            }
            return;
        }
        _ => {}
    }
    app(|a| a.set(if matches!(o, Outcome::Nothing) { Look::Nothing } else { Look::Idle }));
    match o {
        Outcome::Error(e) => message(&e),
        Outcome::Typed(s) => { app(|a| { a.history.insert(0, s); a.history.truncate(HISTORY) }); refresh() }
        Outcome::Files(saved, errors) => {
            match &saved[..] {
                [] => {}
                [one] if one.extension().is_some_and(|e| e == "srt") => reveal(one), // with the text beside it
                [one] => open(one),
                [first, ..] => open(first.parent().unwrap_or(first)), // several: their folder
            }
            if !errors.is_empty() { message(&errors.join("\n\n")) }
        }
        _ => {}
    }
    app(App::install_update); // one that waited for this to end
}

fn check_later() { app(|a| if a.config.update { a.check_update(false) }); }

/// Says something once the button is idle: now, or when this dictation has ended.
pub fn hint(text: &str) { app(|a| if a.idle() { a.note(text, 4000) } else { a.hint = Some(text.into()) }); }

fn message(text: &str) {
    eprintln!("{text}");
    if panel::busy() { app(|a| a.note(text, 6000)); return }
    panel::show(TITLE, &[panel::Item::Title(TITLE), panel::Item::Text(text)], &[t!("بستن", "Close")]);
}

/// Opens a file, a folder or an address in its program.
pub fn open(p: &Path) { let mut c = Command::new("xdg-open"); c.arg(p); if !super::start(c) { message(&tf!("این باز نشد:\n{}", "This could not be opened:\n{}", p.display())) } }
fn reveal(p: &Path) {
    let p = p.to_path_buf();
    std::thread::spawn(move || if !portal::reveal(&p) { later(move || open(p.parent().unwrap_or(&p))) });
}

/// Offers the new version.
fn offer_update() {
    let Some(r) = app(|a| a.release.clone().filter(|_| !a.downloading)).flatten() else { return };
    if !shared::ask_update(&r) { return }
    app(|a| a.downloading = true);
    refresh();
    std::thread::spawn(move || {
        let r = update::download(&r, &|p| report(Outcome::Downloading(p)));
        report(Outcome::Downloaded(r));
    });
}

/// Asks for audio files.
fn pick_files() -> Vec<PathBuf> {
    unsafe {
        let d = gtk_file_chooser_native_new(c(t!("انتخاب فایل صوتی", "Choose audio files")).as_ptr(), null_mut(), 0, std::ptr::null(), std::ptr::null());
        gtk_file_chooser_set_select_multiple(d, 1);
        for (name, types) in [("Audio / Video", &["audio/*", "video/*", "application/ogg"][..]), ("All files", &[])] {
            let f = gtk_file_filter_new();
            gtk_file_filter_set_name(f, c(name).as_ptr());
            for t in types { gtk_file_filter_add_mime_type(f, c(t).as_ptr()) }
            if types.is_empty() { gtk_file_filter_add_pattern(f, c"*".as_ptr()) }
            gtk_file_chooser_add_filter(d, f);
        }
        let mut files = Vec::new();
        if gtk_native_dialog_run(d) == -3 {
            let l = gtk_file_chooser_get_filenames(d);
            let mut p = l;
            while !p.is_null() { files.extend(super::take_path((*p).data.cast())); p = (*p).next }
            g_slist_free(l);
        }
        g_object_unref(d);
        files
    }
}

pub fn menu() {
    let Some(s) = state() else { return };
    let mics = audio::microphones();
    menu::shows(&s.history, &mics);
    menu::popup(shared::menu(&s, &mics), None);
}

/// Does what was chosen in the menu or the settings; `history` and `mics` as they were shown. False: it failed.
pub fn command(cmd: usize, history: &[String], mics: &[String]) -> bool {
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
        3 => setup::set_autostart(!setup::autostart()),
        4 => quit(),
        5 => change(&|c| c.live = !c.live),
        6 => { let files = pick_files(); app(|a| a.convert(files)); }
        7 => { app(|a| a.cancel.store(true, Relaxed)); }
        8 => change(&|c| c.rules.commands = !c.rules.commands),
        9 => change(&|c| c.rules.fix = !c.rules.fix),
        20 => open(&shared::words()),
        21 => change(&|c| c.srt = !c.srt),
        22 => hide_or_show(),
        23 => about::about(),
        24 => { app(|a| { if a.idle() { a.note(t!("در حال بررسی...", "Checking..."), 1500) } a.check_update(true) }); }
        25 => change(&|c| c.update = !c.update),
        26 => offer_update(),
        27 => settings::show(),
        28 | 29 => {
            speak(cmd == 29);
            change(&|c| c.english = cmd == 29);
            settings::rename();
        }
        100..200 => if let Some(t) = history.get(cmd - 100) {
            let ok = typing::copy(t.trim());
            done = ok;
            app(|a| if a.idle() { a.note(if ok { t!("کپی شد", "Copied") } else { t!("کپی نشد", "Not copied") }, 1500) });
        },
        200.. => change(&|c| c.mic = if cmd == 200 { String::new() } else { mics.get(cmd - 201).cloned().unwrap_or_default() }),
        10..20 => {
            if keys::set(cmd - 10) {
                change(&|c| c.hotkey = cmd - 10);
                app(App::tip);
            } else {
                done = false;
                if let Some(k) = app(|a| a.config.hotkey) { keys::set(k); }
                message(&tf!("کلید {} را برنامهٔ دیگری گرفته است. کلید دیگری انتخاب کنید.", "Another program uses {}. Choose another shortcut.", HOTKEYS[cmd - 10]));
            }
        }
        _ => {}
    }
    refresh();
    done
}
impl App { fn tip(&mut self) { self.tray.tip(&format!("{TITLE}: {}", HOTKEYS[self.config.hotkey])) } }

/// The language of the windows, and the side they begin at.
fn speak(english: bool) {
    lang::set(english);
    unsafe { gtk_widget_set_default_direction(if english { 1 } else { 2 }) };
}

pub fn hide_or_show() {
    app(|a| {
        a.config.hidden = !a.config.hidden;
        a.save();
        a.show_button();
    });
}

/// The end, also in the middle of a question or while the recognizer is at work.
fn quit() -> ! {
    app(|a| a.stop.store(true, Relaxed));
    keys::release();
    typing::restore();
    let _ = std::fs::remove_file(socket()); // last: whoever waits for the end, like an update, starts the next one now
    std::process::exit(0)
}

fn socket() -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_dir()) {
        Some(p) => p.join("avatype.sock"),
        None => crate::config::dir().join("avatype.sock"), // not /tmp, which others can write to
    }
}
/// Tells the running program what to do; false: none is running.
pub fn tell(what: &str) -> bool { UnixStream::connect(socket()).is_ok_and(|mut s| writeln!(s, "{what}").is_ok()) }
fn hear() {
    let p = socket();
    let _ = std::fs::create_dir_all(p.parent().unwrap_or(Path::new("/")));
    let _ = std::fs::remove_file(&p); // of one that has crashed
    let Ok(l) = UnixListener::bind(&p) else { return };
    std::thread::spawn(move || for s in l.incoming().flatten() {
        let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
        let mut line = String::new();
        if BufReader::new(s).read_line(&mut line).is_err() { continue }
        later(move || match line.trim() {
            "toggle" => { app(App::toggle); }
            "settings" => settings::show(),
            "quit" => quit(),
            s => if let Some(p) = s.strip_prefix("page ").and_then(|n| n.parse().ok()) { settings::page(p) },
        });
    });
}

/// Vazirmatn, carried in the program and seen only by it. Fontconfig wants files.
fn fonts(dir: &Path) {
    for (name, b) in [("Vazirmatn-Regular.ttf", &include_bytes!("../../fonts/Vazirmatn-Regular.ttf")[..]), ("Vazirmatn-SemiBold.ttf", include_bytes!("../../fonts/Vazirmatn-SemiBold.ttf"))] {
        let p = dir.join(name);
        if std::fs::metadata(&p).map_or(0, |m| m.len()) != b.len() as u64 { let _ = std::fs::write(&p, b); }
        unsafe { FcConfigAppFontAddFile(null_mut(), super::c_path(&p).as_ptr()) };
    }
}

const HELP: &str = "AvaType: speak, and it is typed where your cursor is.

  avatype              start (or show the settings, if it is running)
  avatype --toggle     start or stop dictation, for a shortcut of your desktop
  avatype --quit       end the program
  avatype --install    install for this user (no root needed), or update
  avatype --uninstall  remove; settings are kept
  avatype --transcribe audio fa|en out.txt [srt]
  avatype --version";

pub fn main(args: Vec<String>) {
    let has = |s: &str| args.iter().any(|a| a == s);
    let after = |s: &str| args.iter().position(|a| a == s).and_then(|i| args.get(i + 1));
    if has("--help") || has("-h") { return println!("{HELP}") }
    if has("--version") { return println!("AvaType {}", about::VERSION) }
    let mut config = Config::load();
    if has("--install") || has("--update") { std::process::exit(setup::install(has("--quiet"), has("--update"))) }
    if has("--uninstall") { std::process::exit(setup::uninstall()) }
    if let Some(t) = after("--type") { // for checking: types into the focused window
        MAIN.get_or_init(|| std::thread::current().id());
        typing::type_text(t);
        std::thread::sleep(Duration::from_millis(500));
        return typing::restore();
    }
    if has("--quit") { tell("quit"); return }
    if let Some(p) = after("--page") { tell(&format!("page {p}")); return }
    if tell(if has("--toggle") { "toggle" } else { "settings" }) { return } // already running
    let (debug, input) = (has("--debug"), after("--input").map(PathBuf::from));

    unsafe {
        MAIN.get_or_init(|| std::thread::current().id());
        let cache = home("XDG_CACHE_HOME", ".cache").join("avatype");
        let _ = std::fs::create_dir_all(&cache);
        fonts(&cache);
        g_set_prgname(c(ID).as_ptr());
        g_set_application_name(c"AvaType".as_ptr());
        // on Wayland a program cannot place a window or keep it above others; through XWayland it can
        gdk_set_allowed_backends(c"x11".as_ptr());
        gdk_set_program_class(c(ID).as_ptr());
        if gtk_init_check(null_mut(), null_mut()) == 0 {
            eprintln!("{}", t!("صفحه‌نمایشی پیدا نشد. در Wayland، بستهٔ xwayland لازم است.", "No display was found. On Wayland, XWayland is needed."));
            std::process::exit(1);
        }
        hear();
        speak(config.english);
        settings::style();
        let icon = cache.join("avatype.png");
        icon_png(&icon, 128);
        gtk_window_set_default_icon_from_file(super::c_path(&icon).as_ptr(), null_mut());
        if config.hotkey >= HOTKEYS.len() { config.hotkey = 0 }
        let (lang, hotkey) = (config.lang, config.hotkey);

        // far right / bottom by default
        let at = config.at.unwrap_or_else(|| {
            let (d, mut r) = (gdk_display_get_default(), Rect::default());
            let m = gdk_display_get_primary_monitor(d);
            gdk_monitor_get_workarea(if m.is_null() { gdk_display_get_monitor(d, 0) } else { m }, &mut r);
            (r.x + r.w - 140, r.y + r.h - 140)
        });
        let win = floating();
        gtk_widget_set_size_request(win, SIZE, SIZE);
        gtk_window_resize(win, SIZE, SIZE);
        gtk_widget_add_events(win, 0x100 | 0x200 | 0x10); // buttons and dragging
        if gdk_screen_is_composited(gtk_widget_get_screen(win)) == 0 {
            // nothing is transparent here: cut the window to the disc
            let g = cairo_region_create();
            for y in 0..SIZE {
                let half = (24.0f32 * 24.0 - (y as f32 + 0.5 - 32.0).powi(2)).max(0.0).sqrt() as i32;
                if half > 0 { cairo_region_union_rectangle(g, &Rect { x: 32 - half, y, w: 2 * half, h: 1 }); }
            }
            gtk_widget_shape_combine_region(win, g);
            cairo_region_destroy(g);
        }
        on_event(win, "draw", |cr| { app(|a| a.draw(cr)); true });
        let mouse = |e: H| { let (mut x, mut y, mut b) = (0.0, 0.0, 0); gdk_event_get_root_coords(e, &mut x, &mut y); gdk_event_get_button(e, &mut b); ((x, y), b) };
        on_event(win, "button-press-event", move |e| {
            let (p, b) = mouse(e);
            if b == 1 { app(|a| if a.drag.is_none() { a.drag = Some((p, a.at, false)) }); }
            true
        });
        on_event(win, "motion-notify-event", move |e| {
            let (p, _) = mouse(e);
            app(|a| if let Some((from, at, moved)) = &mut a.drag {
                let (dx, dy) = (p.0 - from.0, p.1 - from.1);
                *moved |= dx.abs().max(dy.abs()) > 5.0;
                if *moved { a.at = (at.0 + dx as i32, at.1 + dy as i32); gtk_window_move(a.win, a.at.0, a.at.1) }
            });
            true
        });
        on_event(win, "button-release-event", move |e| {
            match mouse(e).1 {
                1 => { app(|a| match a.drag.take() {
                    Some((_, _, true)) => { a.keep_on_screen(); a.save() }
                    Some(_) => a.toggle(),
                    None => {}
                }); }
                3 => menu(),
                _ => {}
            }
            true
        });
        takes_files(win);

        let (tx, rx) = channel();
        std::thread::spawn(move || asr::run(rx, debug, typing::type_text, report));
        let _ = tx.send(Asr::Load(lang)); // recordings made meanwhile wait in the queue
        APP.set(Some(App {
            win, asr: tx, look: Look::Idle, stop: Default::default(), input, config, history: Vec::new(), files: 0, release: None, downloading: false,
            installer: None, bubble: Bubble::new(), tray: Tray::new(&icon), hint: None, cancel: Default::default(), born: Instant::now(), started: Instant::now(),
            level: 0.0, at, drag: None, animated: false, looks: 0, notes: 0,
        }));
        app(|a| { a.keep_on_screen(); a.show_button(); a.tip() });
        for signal in ["size-changed", "monitors-changed"] { on(gdk_screen_get_default(), signal, || { app(App::keep_on_screen); }) }
        // stay above windows that came later
        every(2000, || { if !menu::open() { app(|a| if gtk_widget_get_visible(a.win) != 0 { gdk_window_raise(gtk_widget_get_window(a.win)) }); } true });
        refresh();
        update::clean();
        every(20_000, || { check_later(); every(24 * 3600 * 1000, || { check_later(); true }); false });
        if !keys::set(hotkey) {
            later(move || message(&tf!("کلید {} را برنامهٔ دیگری گرفته است. با راست‌کلیک روی دکمه، کلید دیگری انتخاب کنید.", "Another program uses {}. Right-click the button to choose another shortcut.", HOTKEYS[hotkey])));
        }
        if wayland() { std::thread::spawn(portal::prepare); }
        if has("--toggle") { later(|| { app(App::toggle); }) }
        if !wayland() { std::thread::spawn(move || typing::warm(lang == Lang::Fa)); }
        gtk_main();
    }
}
