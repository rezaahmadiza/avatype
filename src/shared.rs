//! What the program shows and does the same on every system: its state, its menu, the rows of its settings.
use crate::about::VERSION;
use crate::asr::{self, FILE, Lang, Msg as Asr, PROGRESS};
use crate::config::{self, Config};
use crate::lang::{self, t, tf};
use crate::win::H;
use crate::{audio, media, menu, panel, text, update};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}, mpsc::channel};
use std::time::{Duration, Instant};

pub const TITLE: &str = "AvaType";
/// Milliseconds until an automatic check that failed is made again, for example when the internet was not connected yet.
pub const RETRY: u32 = 5 * 60 * 1000;
/// How many dictated texts the menu offers again.
pub const HISTORY: usize = 15;
pub const HOTKEYS: [&str; 5] = ["Ctrl+Shift+Space", "Ctrl+Alt+Space", "Ctrl+Alt+V", "F8", "F9"];

/// What the menu and the settings window show.
#[derive(Clone)]
pub struct State {
    pub config: Config,
    pub history: Vec<String>,
    pub idle: bool,
    /// Converting files, and how many.
    pub file: bool,
    pub files: usize,
    pub release: Option<String>,
    pub downloading: bool,
    pub auto: bool,
}

pub fn default_mic() -> &'static str { if cfg!(windows) { t!("پیش‌فرض ویندوز", "Windows default") } else { t!("پیش‌فرض سیستم", "System default") } }
fn at_start() -> &'static str { if cfg!(windows) { t!("اجرا هنگام روشن شدن ویندوز", "Start with Windows") } else { t!("اجرا هنگام ورود به سیستم", "Start when I log in") } }

/// `--debug`: keeps the last recording and a log of the results next to the settings.
pub fn save_debug(pcm: &[f32], line: &str) {
    use std::io::Write;
    let dir = config::dir().join("debug");
    let _ = std::fs::create_dir_all(&dir);
    let _ = audio::write_wav(&dir.join("last.wav"), pcm);
    if let Ok(mut f) = std::fs::File::options().create(true).append(true).open(dir.join("log.txt")) { let _ = writeln!(f, "{line}"); }
}

/// The user's word list, made with instructions if it is new.
pub fn words() -> PathBuf {
    let p = asr::vocab_path();
    if !p.exists() {
        let _ = std::fs::create_dir_all(config::dir());
        let _ = std::fs::write(&p, t!("# واژه‌نامهٔ AvaType. بعد از ذخیره، از ضبط بعدی اعمال می‌شود.\r\n#\r\n# هر خط یک اسم یا اصطلاح، تا بهتر تشخیص داده شود (تا ۶۴ خط):\r\n# پاستور\r\n#\r\n# یا یک جایگزینی، برای چیزی که همیشه اشتباه نوشته می‌شود:\r\n# کلود کد => Claude Code\r\n\r\n", "# The word list of AvaType. After saving, it is used from the next recording.\r\n#\r\n# One name or term per line, to be recognized better (up to 64 lines):\r\n# AvaType\r\n#\r\n# Or a replacement, for what is always written wrong:\r\n# cloud code => Claude Code\r\n\r\n").replace("\r\n", if cfg!(windows) { "\r\n" } else { "\n" }));
    }
    p
}

/// Offers the new version: does the user want it now?
pub fn ask_update(r: &update::Release) -> bool {
    let (answer, _) = panel::show(t!("به‌روزرسانی", "Update"), &[
        panel::Item::Title(&tf!("نسخهٔ {} آماده است", "Version {} is ready", r.version)),
        panel::Item::Text(&tf!("نسخهٔ فعلی شما {} است. نسخهٔ جدید دانلود و نصب می‌شود و برنامه دوباره باز می‌شود. تنظیمات و واژه‌نامه حفظ می‌شوند.", "You have version {}. The new version is downloaded and installed, and the program starts again. Your settings and word list are kept.", VERSION)),
        panel::Item::Link(t!("تغییرات این نسخه:", "What is new:"), &format!("{}/releases/tag/v{}", update::PROJECT, r.version)),
    ], &[t!("به‌روزرسانی", "Update"), t!("بعداً", "Later")]);
    answer == 1
}

/// The right-click menu. What its items do is `command` of each system.
pub fn menu(State { config: c, history, idle, file, release, downloading, auto, .. }: &State, mics: &[String]) -> H {
    let (m, speech, typing, mic, recent, program, keys, ui) = (menu::new(), menu::new(), menu::new(), menu::new(), menu::new(), menu::new(), menu::new(), menu::new());
    use menu::{add, line, sub};
    add(m, 27, t!("تنظیمات...", "Settings..."), false, true);
    line(m);

    add(speech, 1, "فارسی", c.lang == Lang::Fa, *idle);
    add(speech, 2, "English", c.lang == Lang::En, *idle);
    sub(m, speech, t!("زبان گفتار", "Spoken language"));

    add(typing, 5, t!("تایپ همزمان با حرف زدن", "Type while I speak"), c.live, *idle);
    add(typing, 8, t!("فرمان‌های صوتی (نقطه، ویرگول، خط بعد)", "Voice commands (comma, full stop, new line)"), c.rules.commands, *idle);
    add(typing, 9, t!("اصلاح خودکار (نیم‌فاصله، عددها)", "Automatic corrections (Persian text)"), c.rules.fix, *idle);
    line(typing);
    add(mic, 200, default_mic(), !mics.contains(&c.mic), *idle);
    for (i, name) in mics.iter().enumerate() { add(mic, 201 + i, name, *name == c.mic, *idle) }
    sub(typing, mic, t!("میکروفون", "Microphone"));
    add(typing, 20, t!("واژه‌نامه...", "Word list..."), false, true);
    sub(m, typing, t!("تایپ صوتی", "Dictation"));

    if *file {
        add(m, 7, t!("لغو تبدیل فایل", "Cancel the file"), false, true)
    } else {
        let files = menu::new();
        add(files, 6, t!("انتخاب فایل...", "Choose files..."), false, *idle);
        add(files, 21, t!("ساخت زیرنویس (SRT)", "Make subtitles (SRT)"), c.srt, *idle);
        sub(m, files, t!("تبدیل فایل صوتی", "Audio file to text"))
    }

    for (i, t) in history.iter().enumerate() {
        let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
        let short: String = t.chars().take(60).collect();
        add(recent, 100 + i, &if short.len() < t.len() { format!("{short}...") } else { short }, false, true);
    }
    if history.is_empty() { add(recent, 0, t!("هنوز متنی نیست", "No text yet"), false, false) }
    sub(m, recent, t!("متن‌های اخیر", "Recent texts"));

    for (i, k) in HOTKEYS.iter().enumerate() { add(keys, 10 + i, k, i == c.hotkey, true) }
    sub(program, keys, t!("کلید میانبر", "Shortcut"));
    add(ui, 28, "فارسی", !c.english, true);
    add(ui, 29, "English", c.english, true);
    sub(program, ui, if c.english { "Interface language (زبان برنامه)" } else { "زبان برنامه (Language)" });
    line(program);
    add(program, 22, t!("پنهان کردن دکمه", "Hide the button"), c.hidden, true);
    add(program, 3, at_start(), *auto, true);
    line(program);
    if *downloading || release.is_none() {
        add(program, 24, if *downloading { t!("در حال دانلود نسخهٔ جدید...", "Downloading the new version...") } else { t!("بررسی به‌روزرسانی", "Check for updates") }, false, !*downloading);
    }
    add(program, 25, t!("بررسی خودکار به‌روزرسانی", "Check for updates automatically"), c.update, true);
    line(program);
    add(program, 23, t!("درباره من", "About"), false, true);
    sub(m, program, t!("برنامه", "Program"));

    line(m);
    if let (Some(v), false) = (release, *downloading) { add(m, 26, &tf!("به‌روزرسانی به نسخهٔ {v}...", "Update to version {v}..."), false, true) }
    add(m, 4, t!("خروج", "Exit"), false, true);
    m
}

/// `--transcribe audio fa|en out.txt [live|srt]`: no window, for checking the recognizer. `live`: as realtime dictation
/// would type it, with the audio second at which each part comes.
pub fn transcribe_file(a: &[String]) -> Result<(), String> {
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

// The settings window: pages of rows. The icons are letters of the Windows icon font.
pub fn pages() -> [(char, &'static str); 5] {
    [('\u{E713}', t!("عمومی", "General")), ('\u{E720}', t!("تایپ صوتی", "Dictation")), ('\u{E8D6}', t!("فایل صوتی", "Audio files")), ('\u{E81C}', t!("متن‌های اخیر", "Recent texts")), ('\u{E946}', t!("درباره و به‌روزرسانی", "About and updates"))]
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act { Page(usize), Cmd(usize), Mics, Keys, Url(&'static str) }

#[derive(Clone, PartialEq, Debug)]
pub enum Row {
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

pub fn rows(s: &State, page: usize) -> Vec<Row> {
    use Row::*;
    let c = &s.config;
    match page {
        0 => vec![
            Hero(tf!("با {} شروع کنید", "Press {} to start", HOTKEYS[c.hotkey]), t!("مکان‌نما را در هر فیلدی بگذارید، کلید را بزنید و حرف بزنید.", "Put the cursor in any text field, press the keys and speak.").into()),
            Pick('\u{E774}', t!("زبان گفتار", "Spoken language"), t!("زبانی که با آن حرف می‌زنید", "The language you speak"), vec![("فارسی", c.lang == Lang::Fa, 1), ("English", c.lang == Lang::En, 2)], s.idle),
            Button('\u{E765}', t!("کلید میانبر", "Shortcut").into(), t!("شروع و پایان ضبط در هر برنامه‌ای", "Starts and stops recording in any program").into(), HOTKEYS[c.hotkey].into(), Act::Keys, false, true),
            Pick('\u{F2B7}', t!("زبان برنامه", "Interface language"), t!("Interface language", "زبان برنامه"), vec![("فارسی", !lang::english(), 28), ("English", lang::english(), 29)], true),
            Toggle('\u{E7B3}', t!("نمایش دکمهٔ شناور", "Show the floating button"), t!("دکمهٔ پنهان هنگام ضبط خودش ظاهر می‌شود", "A hidden button still appears while recording"), !c.hidden, 22, true),
            Toggle('\u{E7E8}', at_start(), t!("برنامه همیشه آمادهٔ کار باشد", "So that it is always ready"), s.auto, 3, true),
        ],
        1 => vec![
            Button('\u{E720}', t!("میکروفون", "Microphone").into(), if cfg!(windows) { t!("اگر وصل نباشد، پیش‌فرض ویندوز به کار می‌رود", "If it is not connected, the Windows default is used") } else { t!("اگر وصل نباشد، پیش‌فرض سیستم به کار می‌رود", "If it is not connected, the system default is used") }.into(), if c.mic.is_empty() { default_mic().into() } else { c.mic.clone() }, Act::Mics, false, s.idle),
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
