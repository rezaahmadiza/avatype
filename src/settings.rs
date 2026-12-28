//! The settings window: a drawn window with pages of cards. What a card does is a command of the right-click menu, so
//! both always act the same.
use crate::about::VERSION;
use crate::asr::{FILE, Lang, PROGRESS};
use crate::draw::{self, Look};
use crate::win::*;
use crate::{HOTKEYS, State, lang::{self, t, tf}, menu};
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

fn pages() -> [(char, &'static str); 5] {
    [('\u{E713}', t!("عمومی", "General")), ('\u{E720}', t!("تایپ صوتی", "Dictation")), ('\u{E8D6}', t!("فایل صوتی", "Audio files")), ('\u{E81C}', t!("متن‌های اخیر", "Recent texts")), ('\u{E946}', t!("درباره و به‌روزرسانی", "About and updates"))]
}
const FILES: usize = 2;
const TICK: usize = 1;
const SIDE: f32 = 224.0;

#[derive(Clone, Copy, PartialEq)]
enum Act { Page(usize), Cmd(usize), Mics, Keys, Url(&'static str) }

enum Row {
    Hero(String, String),
    Section(&'static str),
    Toggle(char, &'static str, &'static str, bool, usize, bool),
    /// Two or more choices side by side: label, chosen, command
    Pick(char, &'static str, &'static str, Vec<(&'static str, bool, usize)>, bool),
    /// A value or a verb in a button; the last two: stands out, enabled
    Button(char, String, String, String, Act, bool, bool),
    Drop(bool),
    Progress(String, f32),
    Recent(usize, String),
    Empty(&'static str),
    Text(&'static str),
    /// Who made it, with a heart
    Credit,
}

struct Theme { back: u32, card: u32, line: u32, text: u32, dim: u32, accent: u32, tint: u32, on_accent: u32, side: (u32, u32) }
const LIGHT: Theme = Theme { back: 0xF4F6FB, card: 0xFFFFFF, line: 0xE1E6EF, text: 0x1A2333, dim: 0x5D6980, accent: 0x1F63CC, tint: 0xE6EEFB, on_accent: 0xFFFFFF, side: (0x243A63, 0x131F38) };
const DARK: Theme = Theme { back: 0x12161D, card: 0x1D232E, line: 0x2D3646, text: 0xEDF1F8, dim: 0x9CA8BB, accent: 0x6BA0FF, tint: 0x24324C, on_accent: 0x0D1524, side: (0x1E2C47, 0x0E1420) };

struct Fonts { title: H, strong: H, normal: H, small: H, icon: H, large: H }
impl Fonts {
    fn new(s: f32) -> Fonts {
        let (px, ui, icons) = (|size: f32| (size * s).round() as i32, crate::font::ui, crate::font::icons);
        Fonts { title: ui(px(21.0), true), strong: ui(px(14.0), true), normal: ui(px(13.5), false), small: ui(px(12.0), false), icon: icons(px(17.0)), large: icons(px(34.0)) }
    }
}
impl Drop for Fonts {
    fn drop(&mut self) { for f in [self.title, self.strong, self.normal, self.small, self.icon, self.large] { unsafe { DeleteObject(f) }; } }
}

struct Ui {
    main: H,
    state: State,
    page: usize,
    scroll: f32,
    /// How far it can scroll.
    max: f32,
    hover: Option<Act>,
    down: Option<Act>,
    focus: Option<Act>,
    /// The keyboard is in use: show where the focus is.
    keys: bool,
    /// What can be pressed, and whether it scrolls with the page.
    hits: Vec<(Rect, Act, bool)>,
    view: Rect,
    /// Switches: command, position now, where it goes.
    moves: Vec<(usize, f32, f32)>,
    /// 1..0 while a page comes in.
    enter: f32,
    motion: bool,
    copied: Option<(usize, Instant)>,
    dark: bool,
    dpi: i32,
    fonts: Fonts,
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
    static OPEN: Cell<H> = const { Cell::new(null_mut()) };
    static STALE: Cell<bool> = const { Cell::new(false) };
}
/// Like `app`: never hold this across a call that pumps messages.
fn ui<R>(f: impl FnOnce(&mut Ui) -> R) -> Option<R> { UI.with(|u| u.try_borrow_mut().ok().and_then(|mut u| u.as_mut().map(f))) }

/// The language of the windows has changed.
pub fn rename() {
    if !OPEN.get().is_null() { unsafe { SetWindowTextW(OPEN.get(), wide(t!("آواتایپ - تنظیمات", "AvaType - Settings")).as_ptr()) }; }
}

/// Something the window shows has changed.
pub fn refresh() {
    if !OPEN.get().is_null() {
        STALE.set(true);
        unsafe { InvalidateRect(OPEN.get(), null(), 0) };
    }
}

fn mix(a: u32, b: u32, k: f32) -> u32 {
    let k = (k.clamp(0.0, 1.0) * 256.0) as u32;
    let f = |s: u32| (((a >> s & 255) * (256 - k) + (b >> s & 255) * k) >> 8) << s;
    f(16) | f(8) | f(0)
}

/// A bitmap drawn on directly (shapes with smooth edges) and by GDI (text).
struct Canvas { dc: H, px: *mut u32, w: i32, h: i32, clip: Cell<Rect>, s: f32, ltr: bool }
#[derive(Clone, Copy)]
struct Area { x: f32, y: f32, w: f32, h: f32 }
fn area(x: f32, y: f32, w: f32, h: f32) -> Area { Area { x, y, w, h } }
impl Area {
    fn grow(self, n: f32) -> Area { area(self.x - n, self.y - n, self.w + 2.0 * n, self.h + 2.0 * n) }
    fn right(self) -> f32 { self.x + self.w }
}

impl Canvas {
    fn rect(&self, a: Area) -> Rect {
        let f = |v: f32| (v * self.s).round() as i32;
        let (l, r) = (f(a.x), f(a.right()));
        // all is laid out for right-to-left; for English, the mirror image
        let (l, r) = if self.ltr { (self.w - r, self.w - l) } else { (l, r) };
        Rect { l, t: f(a.y), r, b: f(a.y + a.h) }
    }

    /// Pixels of a rounded rectangle, or of its outline of the given width. `color`: from the place inside, 0..1.
    fn shape(&self, a: Area, radius: f32, outline: f32, alpha: f32, color: impl Fn(f32, f32) -> u32) {
        let (r, c) = (self.rect(a), self.clip.get());
        let (w, h) = ((r.r - r.l) as f32, (r.b - r.t) as f32);
        let (radius, outline) = ((radius * self.s).min(w / 2.0).min(h / 2.0), outline * self.s);
        unsafe { GdiFlush() };
        for y in r.t.max(c.t)..r.b.min(c.b) {
            for x in r.l.max(c.l)..r.r.min(c.r) {
                let (fx, fy) = ((x - r.l) as f32 + 0.5, (y - r.t) as f32 + 0.5);
                let (dx, dy) = ((fx - w / 2.0).abs() - w / 2.0 + radius, (fy - h / 2.0).abs() - h / 2.0 + radius);
                let d = if dx > 0.0 && dy > 0.0 { dx.hypot(dy) } else { dx.max(dy) } - radius;
                let k = if outline > 0.0 { (0.5 - d).min(d + outline + 0.5) } else { 0.5 - d }.clamp(0.0, 1.0) * alpha;
                if k > 0.0 {
                    // the clip lies inside the bitmap
                    let p = unsafe { &mut *self.px.add((y * self.w + x) as usize) };
                    *p = mix(*p, color(fx / w, fy / h), k);
                }
            }
        }
    }
    fn fill(&self, a: Area, radius: f32, color: u32) { self.shape(a, radius, 0.0, 1.0, |_, _| color) }

    /// The program's button.
    fn button(&self, x: f32, y: f32, size: f32) {
        let r = self.rect(area(x, y, size, size));
        let n = r.r - r.l;
        let mut b = vec![0u32; (n * n) as usize];
        draw::render(&mut b, n as usize, Look::Idle, 0.0, 0.0);
        let c = self.clip.get();
        unsafe { GdiFlush() };
        for y in r.t.max(c.t)..r.b.min(c.b) {
            for x in r.l.max(c.l)..r.r.min(c.r) {
                let (v, p) = (b[((y - r.t) * n + x - r.l) as usize], unsafe { &mut *self.px.add((y * self.w + x) as usize) });
                let rest = 255 - (v >> 24);
                let f = |s: u32| (((v >> s & 255) + (*p >> s & 255) * rest / 255).min(255)) << s;
                *p = f(16) | f(8) | f(0);
            }
        }
    }

    /// `flags` of DrawText: 0 far side, 1 center, 2 near side (where reading starts); one line with "..." unless 0x10.
    fn text(&self, font: H, s: &str, a: Area, color: u32, flags: u32) -> i32 {
        if s.is_empty() { return 0 }
        let rtl = s.chars().any(|c| ('\u{600}'..'\u{700}').contains(&c));
        let one = if flags & 0x10 == 0 { 0x8124 } else { 0 }; // one line, centered, with an ellipsis, may be higher than its place
        let flags = if self.ltr && flags & 1 == 0 { flags ^ 2 } else { flags };
        let mut r = self.rect(a);
        unsafe {
            let old = SelectObject(self.dc, font);
            SetTextColor(self.dc, (color & 255) << 16 | color & 0xFF00 | color >> 16);
            DrawTextW(self.dc, wide(s).as_ptr(), -1, &mut r, 0x800 | flags | one | if rtl { 0x2_0000 } else { 0 });
            SelectObject(self.dc, old);
        }
        r.r - r.l
    }
    fn width(&self, font: H, s: &str) -> f32 { self.text(font, s, area(0.0, 0.0, 600.0, 20.0), 0, 0x400) as f32 / self.s }

    fn clip(&self, r: Rect) {
        self.clip.set(Rect { l: r.l.max(0), t: r.t.max(0), r: r.r.min(self.w), b: r.b.min(self.h) });
        unsafe {
            SelectClipRgn(self.dc, null_mut());
            IntersectClipRect(self.dc, r.l, r.t, r.r, r.b);
        }
    }
}

fn rows(u: &Ui) -> Vec<Row> {
    use Row::*;
    let (s, c) = (&u.state, &u.state.config);
    match u.page {
        0 => vec![
            Hero(tf!("با {} شروع کنید", "Press {} to start", HOTKEYS[c.hotkey].0), t!("مکان‌نما را در هر فیلدی بگذارید، کلید را بزنید و حرف بزنید.", "Put the cursor in any text field, press the keys and speak.").into()),
            Pick('\u{E774}', t!("زبان گفتار", "Spoken language"), t!("زبانی که با آن حرف می‌زنید", "The language you speak"), vec![("فارسی", c.lang == Lang::Fa, 1), ("English", c.lang == Lang::En, 2)], s.idle),
            Button('\u{E765}', t!("کلید میانبر", "Shortcut").into(), t!("شروع و پایان ضبط در هر برنامه‌ای", "Starts and stops recording in any program").into(), HOTKEYS[c.hotkey].0.into(), Act::Keys, false, true),
            Pick('\u{F2B7}', t!("زبان برنامه", "Interface language"), t!("Interface language", "زبان برنامه"), vec![("فارسی", !lang::english(), 28), ("English", lang::english(), 29)], true),
            Toggle('\u{E7B3}', t!("نمایش دکمهٔ شناور", "Show the floating button"), t!("دکمهٔ پنهان هنگام ضبط خودش ظاهر می‌شود", "A hidden button still appears while recording"), !c.hidden, 22, true),
            Toggle('\u{E7E8}', t!("اجرا هنگام روشن شدن ویندوز", "Start with Windows"), t!("برنامه همیشه آمادهٔ کار باشد", "So that it is always ready"), s.auto, 3, true),
        ],
        1 => vec![
            Button('\u{E720}', t!("میکروفون", "Microphone").into(), t!("اگر وصل نباشد، پیش‌فرض ویندوز به کار می‌رود", "If it is not connected, the Windows default is used").into(), if c.mic.is_empty() { t!("پیش‌فرض ویندوز", "Windows default").into() } else { c.mic.clone() }, Act::Mics, false, s.idle),
            Toggle('\u{E945}', t!("تایپ همزمان با حرف زدن", "Type while I speak"), t!("حالت عادی کمی دقیق‌تر است", "Typing at the end is a little more accurate"), c.live, 5, s.idle),
            Section(t!("پردازش متن", "Text processing")),
            Toggle('\u{E8BD}', t!("فرمان‌های صوتی", "Voice commands"), t!("با گفتن نقطه، ویرگول، علامت سؤال، خط بعد", "Say comma, full stop, question mark, new line"), c.rules.commands, 8, s.idle),
            Toggle('\u{E8D2}', t!("اصلاح خودکار", "Automatic corrections"), t!("نیم‌فاصله، علامت‌های فارسی و عددها با رقم", "Persian spacing, punctuation and numbers"), c.rules.fix, 9, s.idle),
            Button('\u{E82D}', t!("واژه‌نامهٔ شخصی", "Personal word list").into(), t!("اسم‌ها، اصطلاحات و جایگزینی‌های شما", "Your names, terms and replacements").into(), t!("ویرایش", "Edit").into(), Act::Cmd(20), false, true),
        ],
        2 => vec![
            if s.file {
                let (done, n) = (PROGRESS.load(Relaxed), FILE.load(Relaxed).max(1));
                Progress(if s.files > 1 { tf!("تبدیل فایل {n} از {}: {}٪", "File {n} of {}: {}%", s.files, done / 10) } else { tf!("تبدیل فایل به متن: {}٪", "Turning the file into text: {}%", done / 10) }, done as f32 / 1000.0)
            } else { Drop(s.idle) },
            Toggle('\u{E7F0}', t!("ساخت زیرنویس (SRT)", "Make subtitles (SRT)"), t!("علاوه بر متن، یک فایل زیرنویس با پسوند srt هم ساخته شود", "Also saves a subtitle file (.srt), besides the text"), c.srt, 21, s.idle),
            Text(if c.srt {
                t!("متن با پسوند txt و زیرنویس با پسوند srt کنار فایل اصلی ذخیره می‌شوند و فایل موجود بازنویسی نمی‌شود. زبان همان زبان گفتار برنامه است.", "The text (.txt) and the subtitles (.srt) are saved beside the file and never replace a file. The language is your spoken language.")
            } else {
                t!("متن کنار فایل اصلی با پسوند txt ذخیره می‌شود و فایل موجود بازنویسی نمی‌شود. زبان همان زبان گفتار برنامه است.", "The text is saved beside the file as txt, and never replaces a file. The language is your spoken language.")
            }),
        ],
        3 if s.history.is_empty() => vec![Empty(t!("هنوز متنی نیست. اولین ضبط شما اینجا دیده می‌شود.", "No text yet. Your first recording will appear here."))],
        3 => [Text(t!("برای کپی، روی هر متن کلیک کنید. متن‌ها فقط در حافظه‌اند و با خروج از برنامه پاک می‌شوند.", "Click a text to copy it. Texts are kept in memory only and are gone when you exit."))].into_iter()
            .chain(s.history.iter().enumerate().map(|(i, t)| Recent(i, t.split_whitespace().collect::<Vec<_>>().join(" ")))).collect(),
        _ => vec![
            Hero(tf!("آواتایپ نسخهٔ {VERSION}", "AvaType {VERSION}"), t!("تبدیل گفتار به متن", "Speech to text").into()),
            match &s.release {
                _ if s.downloading => Button('\u{E896}', t!("در حال دانلود نسخهٔ جدید", "Downloading the new version").into(), t!("بعد از دانلود، برنامه دوباره باز می‌شود", "The program starts again after that").into(), t!("کمی صبر کنید", "Please wait").into(), Act::Cmd(0), false, false),
                Some(v) => Button('\u{E896}', tf!("نسخهٔ {v} آماده است", "Version {v} is ready"), t!("تنظیمات و واژه‌نامه حفظ می‌شوند", "Your settings and word list are kept").into(), t!("به‌روزرسانی", "Update").into(), Act::Cmd(26), true, true),
                None => Button('\u{E895}', t!("به‌روزرسانی", "Update").into(), t!("نسخهٔ جدید از گیت‌هاب گرفته می‌شود", "New versions come from GitHub").into(), t!("بررسی", "Check").into(), Act::Cmd(24), true, true),
            },
            Toggle('\u{E823}', t!("بررسی خودکار به‌روزرسانی", "Check for updates automatically"), t!("روزی یک بار؛ بدون تأیید شما نصب نمی‌شود", "Once a day; nothing is installed without asking"), c.update, 25, true),
            Button('\u{E943}', t!("کد برنامه", "Source code").into(), t!("نرم‌افزار آزاد با مجوز GPL نسخهٔ ۳ یا بالاتر", "Free software, GPL version 3 or later").into(), t!("گیت‌هاب", "GitHub").into(), Act::Url(crate::update::PROJECT), false, true),
            Button('\u{E8F1}', t!("کتابخانهٔ تشخیص گفتار", "Speech recognition library").into(), t!("متن‌باز، روی همین کامپیوتر و بدون ارسال صدا", "Open source, on this computer, sends no audio").into(), "tinyasr".into(), Act::Url("https://github.com/dkaraush/tinyasr"), false, true),
            Credit,
        ],
    }
}

impl Ui {
    fn theme(&self) -> &'static Theme { if self.dark { &DARK } else { &LIGHT } }

    fn hit(&mut self, c: &Canvas, a: Area, act: Act, content: bool) { self.hits.push((c.rect(a), act, content)) }

    fn ring(&self, c: &Canvas, a: Area, radius: f32, act: Act, color: u32) {
        if self.keys && self.focus == Some(act) { c.shape(a.grow(3.0), radius + 3.0, 2.0, 1.0, |_, _| color) }
    }

    fn sidebar(&mut self, c: &Canvas, w: f32, h: f32) {
        let t = self.theme();
        let x = w - SIDE;
        c.shape(area(x, 0.0, SIDE, h), 0.0, 0.0, 1.0, |_, y| mix(t.side.0, t.side.1, y));
        c.button(w - 24.0 - 48.0, 24.0, 48.0);
        c.text(self.fonts.strong, t!("آواتایپ", "AvaType"), area(x + 16.0, 27.0, SIDE - 100.0, 22.0), 0xFFFFFF, 2);
        c.text(self.fonts.small, t!("گفتار به متن", "Speech to text"), area(x + 16.0, 49.0, SIDE - 100.0, 20.0), 0xB4C1DA, 2);
        let page = self.page;
        let mut item = |y: f32, icon: char, name: &str, act: Act, on: bool| {
            let a = area(x + 12.0, y, SIDE - 24.0, 42.0);
            let k = if on { 0.18 } else if self.hover == Some(act) { 0.09 } else { 0.0 };
            c.shape(a, 9.0, 0.0, k, |_, _| 0xFFFFFF);
            if on { c.fill(area(a.right() - 4.0, y + 12.0, 3.0, 18.0), 1.5, 0x7FB0FF) }
            let color = if on { 0xFFFFFF } else { 0xC9D3E6 };
            c.text(self.fonts.icon, &icon.to_string(), area(a.right() - 42.0, y, 30.0, 42.0), color, 1);
            c.text(if on { self.fonts.strong } else { self.fonts.normal }, name, area(a.x + 8.0, y, a.w - 56.0, 42.0), color, 2);
            self.ring(c, a.grow(-3.0), 7.0, act, 0xFFFFFF);
            self.hit(c, a, act, false);
        };
        for (i, (icon, name)) in pages().iter().enumerate() { item(104.0 + i as f32 * 46.0, *icon, name, Act::Page(i), i == page) }
        item(h - 58.0, '\u{E711}', t!("خروج از برنامه", "Exit"), Act::Cmd(4), false);
    }

    /// Draws one row at `y`; returns its height.
    fn row(&mut self, c: &Canvas, row: &Row, x: f32, y: f32, w: f32) -> f32 {
        let t = self.theme();
        let right = x + w;
        let card = |a: Area, hot: bool| {
            c.fill(a, 11.0, if hot { mix(t.line, t.accent, 0.45) } else { t.line });
            c.fill(a.grow(-1.0), 10.0, t.card);
        };
        // icon, title and explanation on the right; `rest`: room for the control on the left
        let label = |u: &Ui, icon: char, title: &str, sub: &str, rest: f32, on: bool| {
            let k = if on { 0.0 } else { 0.55 };
            c.fill(area(right - 54.0, y + 15.0, 38.0, 38.0), 10.0, t.tint);
            c.text(u.fonts.icon, &icon.to_string(), area(right - 54.0, y + 15.0, 38.0, 38.0), mix(t.accent, t.tint, k), 1);
            let a = area(x + rest, y + 11.0, w - rest - 68.0, 24.0);
            c.text(u.fonts.strong, title, a, mix(t.text, t.card, k), 2);
            c.text(u.fonts.small, sub, area(a.x, y + 35.0, a.w, 20.0), mix(t.dim, t.card, k), 2);
        };
        match row {
            Row::Hero(title, sub) => {
                let a = area(x, y, w, 100.0);
                let (from, to) = if self.dark { (0x1B3F86, 0x2B66C9) } else { (0x1A56BE, 0x4A8DF0) };
                c.shape(a, 14.0, 0.0, 1.0, |x, y| mix(from, to, x * 0.7 + (1.0 - y) * 0.3));
                // sound waves behind the text
                for i in 0..15 {
                    let k = i as f32;
                    let n = 10.0 + 26.0 * ((k * 0.9).sin() * (k * 0.37).cos()).abs();
                    c.shape(area(x + 22.0 + k * 8.0, y + 50.0 - n, 3.5, 2.0 * n), 1.75, 0.0, 0.05 + 0.016 * (15.0 - k), |_, _| 0xFFFFFF);
                }
                c.button(right - 88.0, y + 14.0, 72.0);
                c.text(self.fonts.title, title, area(x + 16.0, y + 20.0, w - 116.0, 34.0), 0xFFFFFF, 2);
                c.text(self.fonts.normal, sub, area(x + 16.0, y + 54.0, w - 116.0, 24.0), 0xE3EDFF, 2);
                100.0
            }
            Row::Section(s) => {
                c.text(self.fonts.strong, s, area(x, y + 8.0, w - 4.0, 24.0), t.text, 2);
                32.0
            }
            Row::Toggle(icon, title, sub, on, cmd, enabled) => {
                let (a, act) = (area(x, y, w, 68.0), Act::Cmd(*cmd));
                card(a, *enabled && self.hover == Some(act));
                label(self, *icon, title, sub, 76.0, *enabled);
                let to = *on as i32 as f32;
                let pos = match self.moves.iter_mut().find(|m| m.0 == *cmd) {
                    Some(m) => { m.2 = to; if !self.motion { m.1 = to } m.1 }
                    None => { self.moves.push((*cmd, to, to)); to }
                };
                let (sx, sy) = (x + 18.0, y + 22.0);
                let off = mix(t.dim, t.card, 0.45);
                let track = mix(off, t.accent, pos);
                c.fill(area(sx, sy, 44.0, 24.0), 12.0, if *enabled { track } else { mix(track, t.card, 0.55) });
                // right to left: on is at the left
                c.fill(area(sx + 23.0 - 20.0 * pos, sy + 3.0, 18.0, 18.0), 9.0, if self.dark && pos > 0.5 { t.on_accent } else { 0xFFFFFF });
                self.ring(c, a, 11.0, act, t.accent);
                if *enabled { self.hit(c, a, act, true) }
                68.0
            }
            Row::Pick(icon, title, sub, options, enabled) => {
                card(area(x, y, w, 68.0), false);
                let n = options.len() as f32;
                label(self, *icon, title, sub, 40.0 + 84.0 * n, *enabled);
                c.fill(area(x + 16.0, y + 15.0, 84.0 * n + 6.0, 38.0), 10.0, mix(t.back, t.line, 0.6));
                for (i, (name, on, cmd)) in options.iter().enumerate() {
                    // the first at the right
                    let (a, act) = (area(x + 19.0 + 84.0 * (n - 1.0 - i as f32), y + 18.0, 84.0, 32.0), Act::Cmd(*cmd));
                    if *on { c.fill(a, 8.0, if *enabled { t.accent } else { mix(t.accent, t.card, 0.55) }) }
                    let color = if *on { t.on_accent } else if self.hover == Some(act) { t.accent } else { t.dim };
                    c.text(if *on { self.fonts.strong } else { self.fonts.normal }, name, a, color, 1);
                    self.ring(c, a, 8.0, act, t.accent);
                    if *enabled { self.hit(c, a, act, true) }
                }
                68.0
            }
            Row::Button(icon, title, sub, text, act, main, enabled) => {
                let list = matches!(act, Act::Mics | Act::Keys);
                let more = if list { 24.0 } else { 0.0 };
                let bw = (c.width(self.fonts.normal, text) + 32.0 + more).clamp(92.0, w * 0.42);
                card(area(x, y, w, 68.0), false);
                label(self, *icon, title, sub, bw + 32.0, *enabled);
                let (a, hot) = (area(x + 16.0, y + 17.0, bw, 34.0), *enabled && self.hover == Some(*act));
                let color = if *main {
                    c.fill(a, 8.0, if hot { mix(t.accent, t.text, 0.18) } else { t.accent });
                    t.on_accent
                } else {
                    c.fill(a, 8.0, if hot { t.accent } else { t.line });
                    c.fill(a.grow(-1.0), 7.0, if hot { t.tint } else { mix(t.card, t.back, 0.6) });
                    if *enabled { t.text } else { t.dim }
                };
                c.text(self.fonts.normal, text, area(a.x + 12.0 + more, a.y, a.w - 24.0 - more, a.h), color, 1);
                if list { c.text(self.fonts.icon, "\u{E70D}", area(a.x + 6.0, a.y + 1.0, 24.0, a.h), t.dim, 1); }
                self.ring(c, a, 8.0, *act, t.accent);
                if *enabled { self.hit(c, a, *act, true) }
                68.0
            }
            Row::Drop(enabled) => {
                let (a, act) = (area(x, y, w, 196.0), Act::Cmd(6));
                let hot = *enabled && self.hover == Some(act);
                c.fill(a, 14.0, mix(t.line, t.accent, if hot { 1.0 } else { 0.5 }));
                c.fill(a.grow(-1.5), 12.5, if hot { t.tint } else { mix(t.card, t.tint, 0.5) });
                c.fill(area(x + w / 2.0 - 36.0, y + 26.0, 72.0, 72.0), 36.0, t.accent);
                c.text(self.fonts.large, "\u{E898}", area(x + w / 2.0 - 36.0, y + 26.0, 72.0, 72.0), t.on_accent, 1);
                c.text(self.fonts.title, if *enabled { t!("فایل‌ها را اینجا رها کنید", "Drop files here") } else { t!("بعد از پایان ضبط", "After the recording") }, area(x, y + 108.0, w, 34.0), t.text, 1);
                c.text(self.fonts.normal, t!("یا برای انتخاب کلیک کنید: صدا، ویدیو، ویس تلگرام و واتساپ", "Or click to choose: audio, video, Telegram and WhatsApp voice messages"), area(x, y + 144.0, w, 24.0), t.dim, 1);
                self.ring(c, a, 14.0, act, t.accent);
                if *enabled { self.hit(c, a, act, true) }
                196.0
            }
            Row::Progress(title, done) => {
                card(area(x, y, w, 196.0), false);
                c.text(self.fonts.title, title, area(x, y + 34.0, w, 34.0), t.text, 1);
                let bar = area(x + 40.0, y + 88.0, w - 80.0, 10.0);
                c.fill(bar, 5.0, t.line);
                let n = (bar.w * done).max(10.0);
                c.fill(area(bar.right() - n, bar.y, n, bar.h), 5.0, t.accent);
                let (a, act) = (area(x + w / 2.0 - 60.0, y + 124.0, 120.0, 36.0), Act::Cmd(7));
                c.fill(a, 8.0, if self.hover == Some(act) { t.accent } else { t.line });
                c.fill(a.grow(-1.0), 7.0, t.card);
                c.text(self.fonts.normal, t!("لغو", "Cancel"), a, t.text, 1);
                self.ring(c, a, 8.0, act, t.accent);
                self.hit(c, a, act, true);
                196.0
            }
            Row::Recent(i, s) => {
                let (a, act) = (area(x, y, w, 50.0), Act::Cmd(100 + i));
                let hot = self.hover == Some(act);
                card(a, hot);
                let done = self.copied.is_some_and(|c| c.0 == *i);
                if done { c.text(self.fonts.small, t!("کپی شد", "Copied"), area(x + 14.0, y, 60.0, 50.0), t.accent, 0); }
                else { c.text(self.fonts.icon, "\u{E8C8}", area(x + 12.0, y, 28.0, 50.0), if hot { t.accent } else { t.dim }, 1); }
                c.text(self.fonts.normal, s, area(x + 80.0, y, w - 96.0, 50.0), t.text, 2);
                self.ring(c, a, 11.0, act, t.accent);
                self.hit(c, a, act, true);
                50.0
            }
            Row::Empty(s) => {
                c.fill(area(x + w / 2.0 - 40.0, y + 90.0, 80.0, 80.0), 40.0, t.tint);
                c.text(self.fonts.large, "\u{E81C}", area(x + w / 2.0 - 40.0, y + 90.0, 80.0, 80.0), t.accent, 1);
                c.text(self.fonts.normal, s, area(x, y + 186.0, w, 26.0), t.dim, 1);
                212.0
            }
            Row::Credit => {
                let parts = crate::about::credit();
                let heart = 24.0;
                let sizes = parts.map(|p| c.width(self.fonts.normal, p));
                let mut at = x + (w + sizes[0] + heart + sizes[1]) / 2.0;
                let mut part = |font, s: &str, n: f32, color| {
                    at -= n;
                    c.text(font, s, area(at - 2.0, y + 6.0, n + 4.0, 28.0), color, 1);
                };
                part(self.fonts.normal, parts[0], sizes[0], t.dim);
                part(self.fonts.icon, crate::about::HEART, heart, 0xE5283F);
                part(self.fonts.normal, parts[1], sizes[1], t.dim);
                36.0
            }
            Row::Text(s) => {
                c.text(self.fonts.small, s, area(x + 4.0, y + 2.0, w - 8.0, 44.0), t.dim, 0x12);
                if c.width(self.fonts.small, s) > w - 8.0 { 40.0 } else { 22.0 }
            }
        }
    }

    fn draw(&mut self, c: &Canvas) {
        let t = self.theme();
        let (w, h) = (c.w as f32 / c.s, c.h as f32 / c.s);
        self.hits.clear();
        c.clip(Rect { l: 0, t: 0, r: c.w, b: c.h });
        c.fill(area(0.0, 0.0, w, h), 0.0, t.back);
        self.sidebar(c, w, h);
        let (x, inner) = (28.0, w - SIDE - 56.0);
        c.text(self.fonts.title, pages()[self.page].1, area(x, 20.0, inner, 38.0), t.text, 2);
        self.view = c.rect(area(0.0, 68.0, w - SIDE, h - 68.0));
        c.clip(self.view);
        let slide = 16.0 * self.enter * self.enter;
        let mut y = 72.0 - self.scroll + slide;
        for r in rows(self) { y += self.row(c, &r, x, y, inner) + 8.0; }
        self.max = (y - slide + self.scroll + 12.0 - h).max(0.0);
        if self.max > 0.0 {
            let room = h - 80.0;
            let n = (room * room / (room + self.max)).max(30.0);
            c.fill(area(10.0, 72.0 + (room - n) * (self.scroll / self.max).min(1.0), 4.0, n), 2.0, mix(t.back, t.dim, 0.5));
        }
        if self.enter > 0.0 { c.shape(area(0.0, 68.0, w - SIDE, h - 68.0), 0.0, 0.0, self.enter, |_, _| t.back) }
    }

    /// One step of what moves. False: all is still.
    fn step(&mut self) -> bool {
        self.enter = if self.enter < 0.02 { 0.0 } else { self.enter * 0.74 };
        for m in &mut self.moves { m.1 = if (m.2 - m.1).abs() < 0.02 { m.2 } else { m.1 + (m.2 - m.1) * 0.28 } }
        if self.copied.is_some_and(|c| c.1.elapsed() > Duration::from_millis(1300)) { self.copied = None }
        self.moving()
    }
    fn moving(&self) -> bool { self.enter > 0.0 || self.copied.is_some() || self.moves.iter().any(|m| m.1 != m.2) }

    fn go(&mut self, page: usize) {
        if page == self.page { return }
        (self.page, self.scroll, self.enter) = (page, 0.0, if self.motion { 1.0 } else { 0.0 });
        self.moves.clear();
    }

    fn at(&self, x: i32, y: i32) -> Option<Act> {
        let inside = |r: &Rect| x >= r.l && x < r.r && y >= r.t && y < r.b;
        self.hits.iter().find(|h| inside(&h.0) && (!h.2 || inside(&self.view))).map(|h| h.1)
    }

    fn scroll_by(&mut self, n: f32) { self.scroll = (self.scroll + n).clamp(0.0, self.max) }

    /// Moves the focus, and scrolls it into view.
    fn tab(&mut self, step: i32) {
        self.keys = true;
        let n = self.hits.len() as i32;
        if n == 0 { return }
        let now = self.hits.iter().position(|h| Some(h.1) == self.focus).map(|i| i as i32);
        let i = match now { Some(i) => (i + step).rem_euclid(n), None if step > 0 => 0, None => n - 1 };
        let (r, act, content) = self.hits[i as usize];
        self.focus = Some(act);
        if content {
            let s = self.dpi as f32 / 96.0;
            let (over, under) = ((r.b + 12 - self.view.b) as f32 / s, (self.view.t + 12 - r.t) as f32 / s);
            if under > 0.0 { self.scroll_by(-under) } else if over > 0.0 { self.scroll_by(over) }
        }
    }
}

fn paint(h: H) {
    unsafe {
        let mut p: PaintStruct = std::mem::zeroed();
        let dc = BeginPaint(h, &mut p);
        let mut r = Rect::default();
        GetClientRect(h, &mut r);
        let state = if STALE.replace(false) { crate::state() } else { None };
        ui(|u| {
            if let Some(s) = state { u.state = s }
            let info = BitmapInfo { size: 40, w: r.r, h: -r.b, planes: 1, bits: 32, compression: 0, image: 0, xppm: 0, yppm: 0, used: 0, important: 0, colors: 0 };
            let mem = CreateCompatibleDC(dc);
            let mut px = null_mut();
            let bmp = CreateDIBSection(mem, &info, 0, &mut px, null_mut(), 0);
            if !bmp.is_null() {
                let old = SelectObject(mem, bmp);
                SetBkMode(mem, 1);
                let c = Canvas { dc: mem, px, w: r.r, h: r.b, clip: Cell::new(r), s: u.dpi as f32 / 96.0, ltr: lang::english() };
                u.draw(&c);
                if u.scroll > u.max { // the page became shorter
                    u.scroll = u.max;
                    u.draw(&c);
                }
                SelectClipRgn(mem, null_mut());
                BitBlt(dc, 0, 0, r.r, r.b, mem, 0, 0, 0x00CC_0020);
                SelectObject(mem, old);
                DeleteObject(bmp);
            }
            DeleteDC(mem);
            if u.moving() { SetTimer(h, TICK, 15, null_mut()); } else { KillTimer(h, TICK); }
        });
        EndPaint(h, &p);
    }
}

/// A list under its button; returns the command chosen.
fn popup(h: H, act: Act, items: &[(usize, String, bool)]) -> usize {
    let Some(r) = ui(|u| u.hits.iter().find(|x| x.1 == act).map(|x| x.0)).flatten() else { return 0 };
    unsafe {
        let m = menu::new();
        for (id, name, on) in items { menu::add(m, *id, name, *on, true) }
        let mut p = Point { x: r.l, y: r.b + 4 };
        ClientToScreen(h, &mut p);
        menu::track(m, 0, p, h)
    }
}

fn act(h: H, a: Act) {
    let Some((main, s)) = ui(|u| (u.main, u.state.clone())) else { return };
    let mut mics = Vec::new();
    let cmd = match a {
        Act::Page(i) => { ui(|u| u.go(i)); 0 }
        Act::Url(url) => { unsafe { ShellExecuteW(null_mut(), null(), wide(url).as_ptr(), null(), null(), 1) }; 0 }
        Act::Cmd(n) => n,
        Act::Keys => popup(h, a, &HOTKEYS.iter().enumerate().map(|(i, k)| (10 + i, k.0.into(), i == s.config.hotkey)).collect::<Vec<_>>()),
        Act::Mics => {
            mics = crate::audio::microphones();
            let first = (200, t!("پیش‌فرض ویندوز", "Windows default").into(), !mics.contains(&s.config.mic));
            popup(h, a, &[first].into_iter().chain(mics.iter().enumerate().map(|(i, m)| (201 + i, m.clone(), *m == s.config.mic))).collect::<Vec<_>>())
        }
    };
    if cmd > 0 {
        let ok = crate::command(main, cmd, &s.history, &mics);
        if ok && (100..200).contains(&cmd) { ui(|u| u.copied = Some((cmd - 100, Instant::now()))); }
    }
    refresh();
}

unsafe extern "system" fn proc_(h: H, m: u32, w: usize, l: isize) -> isize {
    unsafe {
        let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
        let again = || { InvalidateRect(h, null(), 0); };
        if menu::message(h, m, l) { return 1 }
        match m {
            0x000F => paint(h),
            0x0014 => return 1, // WM_ERASEBKGND: all is painted
            0x0113 => { ui(Ui::step); again() }
            0x0200 => { // mouse move
                let changed = ui(|u| {
                    let a = u.at(x, y);
                    std::mem::replace(&mut u.hover, a) != a
                });
                if changed == Some(true) {
                    TrackMouseEvent(&mut MouseTrack { size: size_of::<MouseTrack>() as u32, flags: 2, hwnd: h, time: 0 });
                    again();
                }
            }
            0x02A3 => { ui(|u| u.hover = None); again() } // the mouse left
            0x0020 if l as u16 == 1 => { // WM_SETCURSOR inside: a hand over what can be pressed
                let hand = ui(|u| {
                    let mut p = Point::default();
                    GetCursorPos(&mut p);
                    ScreenToClient(h, &mut p);
                    u.at(p.x, p.y).is_some()
                }) == Some(true);
                SetCursor(LoadCursorW(null_mut(), if hand { 32649 } else { 32512 } as *const u16));
                return 1;
            }
            0x0201 | 0x0203 => {
                SetCapture(h);
                ui(|u| { u.keys = false; u.down = u.at(x, y); u.focus = u.down });
                again();
            }
            0x0202 => {
                ReleaseCapture();
                if let Some(a) = ui(|u| u.down.take().filter(|d| u.at(x, y) == Some(*d))).flatten() { act(h, a) }
            }
            0x020A => { // wheel
                ui(|u| u.scroll_by(-((w >> 16) as i16 as f32) * 0.6));
                again();
            }
            0x0100 => { // key down
                match w {
                    0x1B => { DestroyWindow(h); return 0 }
                    0x0D | 0x20 => {
                        // pressed anew, still there and enabled
                        if l & 1 << 30 == 0 && let Some(a) = ui(|u| u.focus.filter(|f| u.hits.iter().any(|x| x.1 == *f))).flatten() { act(h, a) }
                    }
                    0x09 => { ui(|u| u.tab(if GetAsyncKeyState(0x10) < 0 { -1 } else { 1 })); }
                    0x28 => { ui(|u| u.tab(1)); }
                    0x26 => { ui(|u| u.tab(-1)); }
                    0x22 => { ui(|u| u.scroll_by(300.0)); }
                    0x21 => { ui(|u| u.scroll_by(-300.0)); }
                    _ => {}
                }
                again();
            }
            0x0233 => { // files dropped
                let files = crate::dropped(w as H);
                ui(|u| u.go(FILES));
                crate::app(|a| a.convert(files));
                refresh();
            }
            0x001A => { // a setting of Windows changed
                ui(|u| u.dark = dark());
                look(h);
                again();
            }
            0x02E0 => { // another DPI
                let dpi = (w & 0xFFFF) as i32;
                ui(|u| { u.dpi = dpi; u.fonts = Fonts::new(dpi as f32 / 96.0) });
                let r = &*(l as *const Rect);
                SetWindowPos(h, null_mut(), r.l, r.t, r.r - r.l, r.b - r.t, 0x14);
                again();
            }
            0x0002 => {
                OPEN.set(null_mut());
                UI.with(|u| u.borrow_mut().take());
            }
            _ => return DefWindowProcW(h, m, w, l),
        }
        0
    }
}

/// Whether Windows is set to dark apps.
fn dark() -> bool {
    let (mut v, mut n) = (1u32, 4u32);
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let r = unsafe { RegGetValueW(crate::HKCU, key.as_ptr(), wide("AppsUseLightTheme").as_ptr(), 0x10, null_mut(), (&raw mut v).cast(), &mut n) };
    r == 0 && v == 0
}

/// The title bar in the window's colors (Windows 11; older versions keep theirs).
fn look(h: H) {
    let Some((dark, back)) = ui(|u| (u.dark, u.theme().back)) else { return };
    let color = (back & 255) << 16 | back & 0xFF00 | back >> 16;
    unsafe {
        let f = GetProcAddress(LoadLibraryExW(wide("dwmapi.dll").as_ptr(), null_mut(), 0x800), c"DwmSetWindowAttribute".as_ptr().cast());
        if f.is_null() { return }
        let set: unsafe extern "system" fn(H, u32, *const u32, u32) -> i32 = std::mem::transmute(f);
        for (what, v) in [(20, dark as u32), (35, color)] { set(h, what, &v, 4); }
    }
}

/// Opens the window, or brings it to the front.
pub fn show(main: H) {
    unsafe {
        if !OPEN.get().is_null() {
            ShowWindow(OPEN.get(), 9); // also from minimized
            SetForegroundWindow(OPEN.get());
            return;
        }
        let Some(state) = crate::state() else { return };
        let (inst, class) = (GetModuleHandleW(null()), wide("AvaTypeSettings"));
        RegisterClassW(&WndClass { style: 0, proc_, cls_extra: 0, wnd_extra: 0, inst, icon: LoadIconW(inst, 1 as *const u16),
            cursor: LoadCursorW(null_mut(), 32512 as *const u16), brush: null_mut(), menu: null(), name: class.as_ptr() });
        const STYLE: u32 = 0x00CA_0000; // caption, close and minimize
        const EX: u32 = 0x0004_0010; // on the taskbar, takes dropped files
        // on the screen where the mouse is
        let mut p = Point::default();
        GetCursorPos(&mut p);
        let at = Rect { l: p.x, t: p.y, r: p.x + 1, b: p.y + 1 };
        let mut mi = MonitorInfo { size: size_of::<MonitorInfo>() as u32, monitor: at, work: at, flags: 0 };
        GetMonitorInfoW(MonitorFromRect(&at, 1), &mut mi);
        let k = mi.work;
        let h = CreateWindowExW(EX, class.as_ptr(), wide(t!("آواتایپ - تنظیمات", "AvaType - Settings")).as_ptr(), STYLE, k.l, k.t, 100, 100, null_mut(), null_mut(), inst, null_mut());
        if h.is_null() { return }
        let dpi = GetDpiForWindow(h).max(96) as i32;
        let mut motion = 1i32;
        SystemParametersInfoW(0x1042, 0, (&raw mut motion).cast(), 0); // the user may have turned animations off
        UI.set(Some(Ui {
            main, state, page: 0, scroll: 0.0, max: 0.0, hover: None, down: None, focus: None, keys: false, hits: Vec::new(), view: Rect::default(), moves: Vec::new(),
            enter: 0.0, motion: motion != 0, copied: None, dark: dark(), dpi, fonts: Fonts::new(dpi as f32 / 96.0),
        }));
        OPEN.set(h);
        look(h);
        let mut r = Rect { l: 0, t: 0, r: 880 * dpi / 96, b: 580 * dpi / 96 };
        AdjustWindowRectExForDpi(&mut r, STYLE, 0, EX, dpi as u32);
        let (w, n) = ((r.r - r.l).min(k.r - k.l), (r.b - r.t).min(k.b - k.t)); // a small screen: the pages scroll
        SetWindowPos(h, null_mut(), (k.l + k.r - w) / 2, (k.t + k.b - n) / 2, w, n, 4);
        ShowWindow(h, 5);
        SetForegroundWindow(h);
    }
}
