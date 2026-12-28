//! What happens to recognized words before they are typed: the user's replacements, spoken commands ("نقطه", "خط بعد"),
//! numbers as digits, Persian half-spaces and punctuation.
//!
//! Works on a stream: text goes out as soon as no later word can change it, and is never taken back. So a space is
//! written before a word, not after it, and punctuation waits for the next word (a command may replace it).

const ZWNJ: char = '\u{200c}';
const MARKS: &[char] = &['.', ',', '،', '؛', ';', ':', '?', '!', '؟', '…'];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rules { pub commands: bool, pub fix: bool }

/// The user's word list: a phrase per line, or `heard => written`.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Vocab { pub phrases: Vec<String>, replace: Vec<(Vec<String>, String)> }

impl Vocab {
    pub fn parse(s: &str) -> Vocab {
        let mut v = Vocab::default();
        for line in s.trim_start_matches('\u{feff}').lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            match line.split_once("=>") {
                Some((a, b)) => {
                    let from: Vec<String> = a.split_whitespace().map(norm).filter(|w| !w.is_empty()).collect();
                    if !from.is_empty() { v.replace.push((from, b.trim().into())) }
                }
                None => v.phrases.push(line.into()),
            }
        }
        v.replace.sort_by_key(|r| std::cmp::Reverse(r.0.len()));
        v
    }
}

#[derive(Clone, Copy)]
enum Command { Mark(char), Lines(usize) }
use Command::*;
/// Longer ones first.
const COMMANDS: &[(&[&str], Command)] = &[
    (&["برو", "خط", "بعد"], Lines(1)), (&["نقطه", "ویرگول"], Mark('؛')), (&["خط", "بعد"], Lines(1)), (&["خط", "جدید"], Lines(1)),
    (&["پاراگراف", "بعد"], Lines(2)), (&["پاراگراف", "جدید"], Lines(2)), (&["علامت", "سوال"], Mark('؟')),
    (&["علامت", "تعجب"], Mark('!')), (&["دو", "نقطه"], Mark(':')), (&["دونقطه"], Mark(':')), (&["ویرگول"], Mark('،')), (&["نقطه"], Mark('.')),
    (&["new", "line"], Lines(1)), (&["new", "paragraph"], Lines(2)), (&["question", "mark"], Mark('?')),
    (&["exclamation", "mark"], Mark('!')), (&["full", "stop"], Mark('.')), (&["comma"], Mark(',')),
];
/// "نقطه" beside these is the word, not the command.
const POINT_BEFORE: &[&str] = &["این", "آن", "ان", "یک", "هر", "چند", "از", "به", "در", "همین", "همان", "کدام", "سه", "بهترین", "تا"];
const POINT_AFTER: &[&str] = &["ضعف", "قوت", "نظر", "عطف", "ای", "شروع", "پایان", "اوج", "مقابل", "به", "مشترک", "اتصال", "امن", "کور", "جوش", "ها", "های"];

fn split(token: &str) -> (&str, &str) {
    let core = token.trim_end_matches(MARKS);
    if core.is_empty() { (token, "") } else { token.split_at(core.len()) }
}
/// For comparing words: one spelling, no half-spaces or vowel marks, small letters.
fn norm(w: &str) -> String {
    split(w).0.chars().filter(|&c| c != ZWNJ && !('\u{64b}'..='\u{652}').contains(&c)).flat_map(char::to_lowercase)
        .map(|c| match c { 'ي' | 'ئ' => 'ی', 'ك' => 'ک', 'ؤ' => 'و', 'أ' | 'إ' => 'ا', c => c }).collect()
}
fn persian(c: char) -> bool { ('\u{620}'..='\u{6d3}').contains(&c) && c.is_alphabetic() }

fn small(w: &str) -> Option<u64> {
    const N: &[(&str, u64)] = &[
        ("یک", 1), ("دو", 2), ("سه", 3), ("چهار", 4), ("پنج", 5), ("شش", 6), ("شیش", 6), ("هفت", 7), ("هشت", 8), ("نه", 9), ("ده", 10),
        ("یازده", 11), ("دوازده", 12), ("سیزده", 13), ("چهارده", 14), ("پانزده", 15), ("پونزده", 15), ("شانزده", 16), ("شونزده", 16),
        ("هفده", 17), ("هجده", 18), ("هیجده", 18), ("نوزده", 19), ("بیست", 20), ("سی", 30), ("چهل", 40), ("پنجاه", 50), ("شصت", 60),
        ("هفتاد", 70), ("هشتاد", 80), ("نود", 90), ("صد", 100), ("یکصد", 100), ("دویست", 200), ("سیصد", 300), ("چهارصد", 400),
        ("پانصد", 500), ("پونصد", 500), ("ششصد", 600), ("شیشصد", 600), ("هفتصد", 700), ("هشتصد", 800), ("نهصد", 900),
    ];
    N.iter().find(|n| n.0 == w).map(|n| n.1)
}
fn scale(w: &str) -> Option<u64> {
    match w { "هزار" => Some(1000), "میلیون" => Some(1_000_000), "میلیارد" => Some(1_000_000_000), _ => None }
}
fn ordinal(w: &str) -> bool { ["سوم", "سیام", "سیم"].contains(&w) || w.strip_suffix('م').is_some_and(|s| small(s).is_some() || scale(s).is_some()) }
/// What may still be added after `v`: 120 -> below 10, 100 -> below 100.
fn room(v: u64) -> u64 { if v % 100 == 0 { 100 } else if v % 10 == 0 && v % 100 >= 20 { 10 } else { 0 } }

fn digits(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 && n >= 10_000 { out.push('٬') } // not in years
        out.push(char::from_u32('۰' as u32 + c as u32 - '0' as u32).unwrap());
    }
    out
}

enum Number { Wait, None, Is(usize, u64) }

enum Match { No, Partial, Yes }

pub struct Formatter {
    rules: Rules,
    replace: Vec<(Vec<String>, String)>,
    queue: Vec<String>,
    mark: String,       // punctuation after the last word, not written yet
    prev: Option<char>, // last character written
    before: String,     // last word written, normalized
    capital: bool,
}

impl Formatter {
    pub fn new(rules: Rules, vocab: &Vocab) -> Formatter {
        Formatter { rules, replace: vocab.replace.clone(), queue: vec![], mark: String::new(), prev: None, before: String::new(), capital: false }
    }

    /// `done`: no more words come; ends with a space, to part it from the next dictation.
    pub fn feed(&mut self, text: &str, done: bool) -> String {
        self.queue.extend(text.split_whitespace().map(String::from));
        let mut out = String::new();
        while !self.queue.is_empty() && self.step(done, &mut out) {}
        if done {
            self.flush(&mut out);
            if self.prev.is_some_and(|c| c != '\n') { self.write(&mut out, " ") }
        }
        out
    }

    fn write(&mut self, out: &mut String, s: &str) {
        out.push_str(s);
        self.prev = s.chars().last().or(self.prev);
    }
    fn flush(&mut self, out: &mut String) {
        let m = std::mem::take(&mut self.mark);
        self.write(out, &m);
    }
    fn word(&mut self, out: &mut String, w: &str, mark: &str) {
        self.flush(out);
        if self.prev.is_some_and(|c| c != '\n') { out.push(' ') }
        let mut w = w.to_string();
        if self.rules.fix && w.chars().any(persian) { w = w.replace('ي', "ی").replace('ك', "ک") }
        if std::mem::take(&mut self.capital) {
            let mut c = w.chars();
            w = c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default();
        }
        self.before = norm(&w);
        self.write(out, &w);
        self.set_mark(mark);
    }
    fn set_mark(&mut self, mark: &str) {
        self.mark = if self.rules.fix && self.prev.is_some_and(|c| persian(c) || ('۰'..='۹').contains(&c)) {
            mark.replace(',', "،").replace('?', "؟").replace(';', "؛")
        } else { mark.into() };
    }

    fn starts(&self, seq: &[impl AsRef<str>], done: bool) -> Match {
        for (i, s) in seq.iter().enumerate() {
            let Some(q) = self.queue.get(i) else { return if done { Match::No } else { Match::Partial } };
            if norm(q) != s.as_ref() || (i + 1 < seq.len() && !split(q).1.is_empty()) { return Match::No }
        }
        Match::Yes
    }

    /// Handles the first word(s) of the queue. false: must wait for more words.
    fn step(&mut self, done: bool, out: &mut String) -> bool {
        for k in 0..self.replace.len() {
            match self.starts(&self.replace[k].0, done) {
                Match::Partial => return false,
                Match::Yes => {
                    let n = self.replace[k].0.len();
                    let (to, mark) = (self.replace[k].1.clone(), split(&self.queue[n - 1]).1.to_string());
                    self.queue.drain(..n);
                    if !to.is_empty() { self.word(out, &to, &mark) }
                    return true;
                }
                Match::No => {}
            }
        }
        if self.rules.commands {
            for (seq, command) in COMMANDS {
                match self.starts(seq, done) {
                    Match::Partial => return false,
                    Match::Yes => {
                        if *seq == ["نقطه"] {
                            if self.mark.is_empty() && POINT_BEFORE.contains(&&*self.before) { continue }
                            if split(&self.queue[0]).1.is_empty() {
                                match self.queue.get(1) {
                                    None if !done => return false,
                                    Some(next) if POINT_AFTER.contains(&&*norm(next)) => continue,
                                    _ => {}
                                }
                            }
                        }
                        self.queue.drain(..seq.len());
                        match *command {
                            Mark(c) => {
                                self.mark = c.into(); // instead of what the model put there
                                self.capital = ".?!".contains(c);
                            }
                            Lines(n) => {
                                self.flush(out);
                                self.write(out, &"\n".repeat(n));
                                self.capital = true;
                            }
                        }
                        return true;
                    }
                    Match::No => {}
                }
            }
        }
        if self.rules.fix {
            match self.number(done) {
                Number::Wait => return false,
                Number::Is(n, v) => {
                    let mark = split(&self.queue[n - 1]).1.to_string();
                    self.queue.drain(..n);
                    self.word(out, &digits(v), &mark);
                    return true;
                }
                Number::None => {}
            }
            let (w, mark) = split(&self.queue[0]);
            if (w == "می" || w == "نمی") && mark.is_empty() {
                match self.queue.get(1) {
                    None if !done => return false,
                    Some(next) if next.starts_with(persian) => {
                        let joined = format!("{w}{ZWNJ}{next}");
                        self.queue.splice(..2, [joined]);
                    }
                    _ => {}
                }
            } else if self.mark.is_empty() && self.prev.is_some_and(persian)
                && ["ها", "های", "هایی", "هایم", "هایت", "هایش", "هایمان", "هایتان", "هایشان", "تر", "ترین"].contains(&w)
            {
                let (w, mark) = (format!("{ZWNJ}{w}"), mark.to_string());
                self.queue.remove(0);
                self.write(out, &w);
                self.set_mark(&mark);
                return true;
            }
        }
        let token = self.queue.remove(0);
        let (w, mark) = split(&token);
        self.word(out, w, mark);
        true
    }

    /// A number in words at the front of the queue, worth writing in digits.
    fn number(&self, done: bool) -> Number {
        let q: Vec<String> = self.queue.iter().map(|t| norm(t)).collect();
        let ends = |i: usize| !split(&self.queue[i]).1.is_empty(); // punctuation ends the number
        let (mut total, mut cur, mut n, mut last_scale) = (0u64, 0u64, 0usize, u64::MAX);
        let mut after_scale = false;
        loop {
            if n > 0 && ends(n - 1) { break }
            let Some(w) = q.get(n) else { if done { break } else { return if n > 0 { Number::Wait } else { Number::None } } };
            if let Some(v) = small(w).filter(|_| n == 0) {
                cur = v;
                n = 1;
            } else if let Some(s) = scale(w).filter(|&s| s < last_scale && (cur > 0 || n == 0)) {
                total += cur.max(1) * s;
                (cur, last_scale, after_scale) = (0, s, true);
                n += 1;
            } else if w == "و" && n > 0 && !ends(n) {
                let Some(next) = q.get(n + 1) else { if done { break } else { return Number::Wait } };
                if ordinal(next) || next == "چند" || next == "اندی" || next == "خرده" { return Number::None }
                let limit = if after_scale && cur == 0 { 1000 } else { room(cur) };
                let Some(v) = small(next).filter(|&v| v < limit) else { break };
                cur += v;
                n += 2;
            } else { break }
        }
        let v = total + cur;
        // single words like "یک", "ده" and "صد" are often not numbers
        if n > 1 && v >= 10 || n == 1 && v > 10 && v != 100 && total == 0 { Number::Is(n, v) } else { Number::None }
    }
}

/// Whole texts, line by line.
pub fn format(text: &str, rules: Rules, vocab: &Vocab) -> String {
    text.split('\n').map(|l| Formatter::new(rules, vocab).feed(l, true).trim().to_string()).collect::<Vec<_>>().join("\n")
}

/// Subtitles from timed words.
pub fn srt(words: &[tinyasr::Word], rules: Rules, vocab: &Vocab) -> String {
    const LINE: usize = 42;
    let mut cues: Vec<(f32, f32, String)> = Vec::new();
    let mut fresh = true;
    for w in words {
        let long = cues.last().is_none_or(|c| w.start - c.1 > 0.7 || w.end - c.0 > 7.0 || c.2.chars().count() + w.text.chars().count() >= 2 * LINE);
        if fresh || long { cues.push((w.start, w.end, String::new())) }
        let c = cues.last_mut().unwrap();
        if !c.2.is_empty() && !w.join { c.2.push(' ') }
        c.2.push_str(&w.text);
        c.1 = w.end.max(c.0);
        fresh = w.text.ends_with(['.', '?', '!', '؟']) && c.2.chars().count() > 15;
    }
    let time = |t: f32| {
        let ms = (t.max(0.0) as f64 * 1000.0).round() as u64;
        format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
    };
    let starts: Vec<f32> = cues.iter().map(|c| c.0).skip(1).chain([f32::MAX]).collect();
    let mut out = String::from("\u{feff}"); // many players need the mark to read Persian
    for (i, ((a, b, text), next)) in cues.iter().zip(starts).enumerate() {
        let mut text = format(text, rules, vocab);
        if text.chars().count() > LINE {
            let mid = text.len() / 2;
            if let Some((at, _)) = text.char_indices().filter(|c| c.1 == ' ').min_by_key(|c| c.0.abs_diff(mid)) { text.replace_range(at..at + 1, "\r\n") }
        }
        // long enough to read, but not into the next one
        let end = b.max(a + 1.0).min(next.max(a + 0.1));
        out.push_str(&format!("{}\r\n{} --> {}\r\n{text}\r\n\r\n", i + 1, time(*a), time(end)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    const ALL: Rules = Rules { commands: true, fix: true };
    /// The same whole, and word by word as in realtime typing.
    fn both(s: &str, v: &str) -> String {
        let v = Vocab::parse(v);
        let whole = Formatter::new(ALL, &v).feed(s, true);
        let mut f = Formatter::new(ALL, &v);
        let mut live: String = s.split(' ').map(|w| f.feed(w, false)).collect();
        live += &f.feed("", true);
        assert_eq!(whole, live, "{s}");
        whole.strip_suffix(' ').unwrap_or(&whole).to_string()
    }
    fn t(s: &str) -> String { both(s, "") }

    #[test]
    fn commands() {
        assert_eq!(t("سلام ویرگول خوبی علامت سؤال"), "سلام، خوبی؟");
        assert_eq!(t("سلام، نقطه."), "سلام.");
        assert_eq!(t("تمام شد نقطه خط بعد فردا می آیم نقطه"), "تمام شد.\nفردا می‌آیم.");
        assert_eq!(t("اول پاراگراف جدید دوم"), "اول\n\nدوم");
        assert_eq!(t("این نقطه ضعف ماست"), "این نقطه ضعف ماست");
        assert_eq!(t("نقطه نظر شما"), "نقطه نظر شما");
        assert_eq!(t("خط تولید و علامت راهنما"), "خط تولید و علامت راهنما");
        assert_eq!(t("موارد دو نقطه نان"), "موارد: نان");
        assert_eq!(t("hello comma world full stop new line next one"), "hello, world.\nNext one");
        let off = Rules { commands: false, fix: true };
        assert_eq!(Formatter::new(off, &Vocab::default()).feed("سلام نقطه", true), "سلام نقطه ");
    }

    #[test]
    fn numbers() {
        for (a, b) in [
            ("بیست و پنج نفر", "۲۵ نفر"), ("سال هزار و چهارصد و سه", "سال ۱۴۰۳"), ("دو هزار", "۲۰۰۰"), ("صد و بیست هزار تومان", "۱۲۰٬۰۰۰ تومان"),
            ("دو میلیون و پانصد هزار", "۲٬۵۰۰٬۰۰۰"), ("پنج نفر", "پنج نفر"), ("یک روز", "یک روز"), ("نه نمی دانم", "نه نمی‌دانم"),
            ("صد بار و هزار بار", "صد بار و هزار بار"), ("هشت و سی دقیقه", "هشت و ۳۰ دقیقه"), ("بیست و پنجم آذر", "بیست و پنجم آذر"),
            ("بیست و چند", "بیست و چند"), ("پانزده، بیست.", "۱۵، ۲۰."), ("بیست و علی", "۲۰ و علی"), ("نهصد و دوازده", "۹۱۲"), ("سی و", "۳۰ و"),
            ("هزار و یک", "۱۰۰۱"), ("بیست و سوم", "بیست و سوم"), ("ده و پنج", "ده و پنج"),
        ] { assert_eq!(t(a), b) }
    }

    #[test]
    fn half_spaces_and_marks() {
        assert_eq!(t("کتاب ها را می خوانم, بزرگ ترین کتاب های من?"), "کتاب‌ها را می‌خوانم، بزرگ‌ترین کتاب‌های من؟");
        assert_eq!(t("كتاب علي"), "کتاب علی");
        assert_eq!(t("Hello, how are you? 3.5"), "Hello, how are you? 3.5");
        assert_eq!(t("بله، ها"), "بله، ها");
        assert_eq!(t("می"), "می");
        assert_eq!(t(""), "");
    }

    #[test]
    fn replacements() {
        let v = "# note\nپاستور\nکلود کد => Claude Code\nکلود=>Claude\nاوم =>";
        assert_eq!(both("با کلود کد، نوشتم اوم با کلود", v), "با Claude Code، نوشتم با Claude");
        assert_eq!(Vocab::parse(v).phrases, ["پاستور"]);
    }

    #[test]
    fn subtitles() {
        let w = |t: &str, start: f32, end: f32| tinyasr::Word { text: t.into(), start, end, join: false };
        let s = srt(&[w("Hello", 0.5, 0.9), w("there", 1.0, 1.4), w("Later", 3.0, 3.2), w("on", 3661.5, 3661.7)], ALL, &Vocab::default());
        assert_eq!(s, "\u{feff}1\r\n00:00:00,500 --> 00:00:01,500\r\nHello there\r\n\r\n2\r\n00:00:03,000 --> 00:00:04,000\r\nLater\r\n\r\n3\r\n01:01:01,500 --> 01:01:02,500\r\non\r\n\r\n");
        let many: Vec<_> = (0..60).map(|i| w("word", i as f32 * 0.3, i as f32 * 0.3 + 0.25)).collect();
        let s = srt(&many, ALL, &Vocab::default());
        assert!(s.split("\r\n").all(|l| l.chars().count() <= 45) && s.matches("word").count() == 60);
    }
}
