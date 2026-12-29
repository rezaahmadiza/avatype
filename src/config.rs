//! Settings, kept as `name=value` lines.
use crate::asr::Lang;
use crate::text::Rules;
use std::path::PathBuf;

#[derive(Clone, PartialEq, Debug)]
pub struct Config {
    pub lang: Lang,
    pub hotkey: usize,
    pub at: Option<(i32, i32)>,
    pub live: bool,
    pub rules: Rules,
    /// Also make subtitles of audio files.
    pub srt: bool,
    /// Look for a new version once a day.
    pub update: bool,
    /// The button shows only while it works.
    pub hidden: bool,
    /// Name of the microphone; empty: the Windows default.
    pub mic: String,
    /// The windows are in English.
    pub english: bool,
}
impl Default for Config {
    fn default() -> Config {
        Config { lang: Lang::Fa, hotkey: 0, at: None, live: false, rules: Rules { commands: true, fix: true }, srt: false, update: true, hidden: false, mic: String::new(), english: false }
    }
}

#[cfg(windows)]
pub fn dir() -> PathBuf { PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("AvaType") }

#[cfg(not(windows))]
pub fn dir() -> PathBuf { crate::linux::home("XDG_CONFIG_HOME", ".config").join("avatype") }

/// Takes over the settings and word list of the program's old name. What is already here stays.
#[cfg(windows)]
pub fn adopt() {
    let (old, new) = (dir().with_file_name(crate::setup::OLD), dir());
    if !old.is_dir() { return }
    let _ = std::fs::create_dir_all(&new);
    for f in ["config.txt", "words.txt", "debug"] {
        if !new.join(f).exists() { let _ = std::fs::rename(old.join(f), new.join(f)); }
    }
    let _ = std::fs::remove_dir(old); // only if it is empty now
}

impl Config {
    /// Also sets the language of the windows.
    pub fn load() -> Config {
        #[cfg(windows)]
        let dirs = [dir(), dir().with_file_name(crate::setup::OLD)]; // not taken over yet: the installer asks too
        #[cfg(not(windows))]
        let dirs = [dir()];
        let c = match dirs.iter().find_map(|d| std::fs::read_to_string(d.join("config.txt")).ok()) {
            Some(s) => Config::parse(&s),
            None => {
                let english = crate::lang::guess_english();
                Config { english, lang: if english { Lang::En } else { Lang::Fa }, ..Config::default() }
            }
        };
        crate::lang::set(c.english);
        c
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(dir());
        let _ = std::fs::write(dir().join("config.txt"), self.text());
    }

    fn parse(s: &str) -> Config {
        let mut c = Config::default();
        if !s.contains('=') {
            // versions before 28 Dec 2026: "fa 0 x y live"
            let f: Vec<&str> = s.split_whitespace().collect();
            let n = |i: usize| f.get(i).and_then(|v| v.parse::<i32>().ok());
            if let Some(l) = f.first() { c.lang = Lang::parse(l) }
            c.hotkey = n(1).unwrap_or(0).max(0) as usize;
            c.at = n(2).zip(n(3));
            c.live = n(4) == Some(1);
            return c;
        }
        let (mut x, mut y) = (None, None);
        for (k, v) in s.lines().filter_map(|l| l.split_once('=')) {
            let on = v == "1";
            match k {
                "lang" => c.lang = Lang::parse(v),
                "hotkey" => c.hotkey = v.parse().unwrap_or(0),
                "x" => x = v.parse().ok(),
                "y" => y = v.parse().ok(),
                "live" => c.live = on,
                "commands" => c.rules.commands = on,
                "fix" => c.rules.fix = on,
                "srt" => c.srt = on,
                "update" => c.update = on,
                "hidden" => c.hidden = on,
                "ui" => c.english = v == "en",
                "mic" => c.mic = v.into(),
                _ => {}
            }
        }
        c.at = x.zip(y);
        c
    }

    fn text(&self) -> String {
        let at = self.at.map_or(String::new(), |(x, y)| format!("x={x}\ny={y}\n"));
        format!("lang={}\nhotkey={}\n{at}live={}\ncommands={}\nfix={}\nsrt={}\nupdate={}\nhidden={}\nui={}\nmic={}\n", self.lang.code(), self.hotkey,
            self.live as i32, self.rules.commands as i32, self.rules.fix as i32, self.srt as i32, self.update as i32, self.hidden as i32, if self.english { "en" } else { "fa" }, self.mic)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip_and_old_format() {
        let c = Config { lang: Lang::En, hotkey: 3, at: Some((-5, 70)), live: true, rules: Rules { commands: false, fix: true }, srt: true, update: false, hidden: true, mic: "Mic (USB=2)".into(), english: true };
        assert_eq!(Config::parse(&c.text()), c);
        assert_eq!(Config::parse(""), Config::default());
        assert_eq!(Config::parse("en 2 10 20 1"), Config { lang: Lang::En, hotkey: 2, at: Some((10, 20)), live: true, ..Config::default() });
    }
}
