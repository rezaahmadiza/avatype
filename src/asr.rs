//! The recognizer thread: owns the tinyasr model, turns queued audio into text, and types it.
use crate::lang::{t, tf};
use crate::live::{Gain, Live};
use crate::text::{Formatter, Rules, Vocab, format, srt};
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::Receiver;
use std::time::Instant;
use std::path::{Path, PathBuf};
use std::sync::{Arc, atomic::{AtomicBool, AtomicU32, Ordering::Relaxed}};
use tinyasr::{DEFAULT_BEAM, Files, Models, Options, Session, Transcription, Vad, VadState, Word};

/// How much of the audio file is done, 0..=1000, and which file it is (from 1).
pub static PROGRESS: AtomicU32 = AtomicU32::new(0);
pub static FILE: AtomicU32 = AtomicU32::new(0);

static VAD: &[u8] = include_bytes!("../models/silero_vad.onnx");
static FA: &[u8] = include_bytes!("../models/fa.tzf");
static EN: &[u8] = include_bytes!("../models/en-fa.tzf");

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lang { Fa, En }
impl Lang {
    pub fn code(self) -> &'static str { if self == Lang::Fa { "fa" } else { "en" } }
    pub fn parse(s: &str) -> Lang { if s == "en" { Lang::En } else { Lang::Fa } }
}

pub enum Msg {
    Load(Lang),
    /// `live`: type while the user speaks
    Start { live: bool, rules: Rules },
    /// Audio files to turn into text files, and subtitles if `srt`
    Files { files: Vec<PathBuf>, srt: bool, rules: Rules, cancel: Arc<AtomicBool> },
    Audio(Vec<f32>),
    Finish,
    /// The microphone failed (already reported): drop this recording.
    Abort,
}
pub enum Outcome {
    /// What was typed
    Typed(String),
    /// Realtime: what is heard so far
    Heard(String),
    /// The text files made from audio files, and what went wrong
    Files(Vec<PathBuf>, Vec<String>),
    Nothing,
    /// A new version (None: there is none, or why it is not known); true: the user asked
    Update(Result<Option<crate::update::Release>, String>, bool),
    /// Percent of the new version downloaded
    Downloading(u32),
    /// Its installer
    Downloaded(Result<PathBuf, String>),
    Error(String),
}

pub fn load(lang: Lang) -> Result<Models, String> {
    let mut m = Models::load(Files { asr: if lang == Lang::Fa { FA } else { EN }, vad: VAD })?;
    m.set_threads(std::thread::available_parallelism().map_or(1, |n| n.get().min(4)));
    Ok(m)
}

/// How strongly the user's words are preferred. tinyasr's own 1.3 hardly helps; from 3 on they push out other words.
const WORDS: f32 = 2.0;

pub fn vocab_path() -> PathBuf { crate::config::dir().join("words.txt") }
pub fn vocab() -> Vocab { Vocab::parse(&std::fs::read_to_string(vocab_path()).unwrap_or_default()) }
fn phrases(v: &Vocab) -> Vec<&str> { v.phrases.iter().map(|s| s.as_str()).collect() }

/// Brings a quiet microphone up to a normal level: the voice detector misses words that are too soft.
fn normalize(pcm: &mut [f32]) {
    if pcm.is_empty() { return }
    let mean = pcm.iter().sum::<f32>() / pcm.len() as f32;
    let mut loud: Vec<f32> = pcm.iter().step_by(pcm.len() / 1_000_000 + 1).map(|x| (x - mean).abs()).collect();
    let k = (loud.len() - 1) * 999 / 1000; // not the very peak: that may be a click
    let peak = *loud.select_nth_unstable_by(k, f32::total_cmp).1;
    let gain = (0.4 / peak.max(1e-6)).clamp(1.0, 60.0);
    pcm.iter_mut().for_each(|x| *x = ((*x - mean) * gain).clamp(-1.0, 1.0));
}

const RATE: usize = 16000;
/// VAD step (32 ms).
const STEP: usize = 512;
/// A pause this long (in steps, 0.8 s) ends a piece, once it has some length (5 s): the model needs context.
const PAUSE: usize = 25;
const MIN: usize = 156;
/// A piece longer than this (10 s) ends at its longest pause so far.
const LONG: usize = 312;
/// Shorter gaps (0.2 s) are not pauses.
const GAP: usize = 6;

/// Cuts a recording at pauses: (start, end, the pause after it) of each piece, in steps. Every piece has speech.
fn cut(speech: &[bool]) -> Vec<(usize, usize, usize)> {
    let mut pauses = Vec::new(); // (start, end) of each silence between speech
    let mut last = None;
    for (i, _) in speech.iter().enumerate().filter(|(_, s)| **s) {
        match last {
            Some(l) if i - l > GAP => pauses.push((l + 1, i)),
            _ => {}
        }
        last = Some(i);
    }
    let Some(last) = last else { return Vec::new() };
    pauses.push((last + 1, last + 1 + PAUSE)); // the end counts as a pause
    let (mut out, mut start, mut k) = (Vec::new(), 0, 0);
    while k < pauses.len() {
        // the first long pause, or before the piece gets too long the longest one
        let first = k;
        let mut best = k;
        loop {
            let (a, b) = pauses[k];
            if k > first && a - start > LONG { break }
            if b - a >= pauses[best].1 - pauses[best].0 { best = k }
            if (b - a >= PAUSE && a - start >= MIN) || k + 1 == pauses.len() { best = k; break }
            k += 1;
        }
        let (a, b) = pauses[best];
        let end = (a + (b - a) / 2).min(speech.len());
        out.push((start, end, b - a));
        start = end;
        k = best + 1;
    }
    out
}

/// Whole recordings: cut at pauses, and each piece decoded by itself. Left to cut it on its own, tinyasr makes pieces
/// of up to 20 s with long pauses inside, after which the model tends to skip whole phrases; and fed as the audio
/// arrives, it throws away what its voice detector has not yet taken for speech. `paragraphs`: a new line at long
/// pauses, for files only (in a chat it would send the message).
pub fn transcribe(m: &Models, lang: Lang, mut pcm: Vec<f32>, vocab: &Vocab, paragraphs: bool, cancel: Option<&AtomicBool>) -> Result<(String, Vec<Word>), String> {
    normalize(&mut pcm);
    let vad = Vad::from_onnx(VAD)?;
    let (mut state, mut on) = (VadState::new(), false);
    let mut speech = Vec::with_capacity(pcm.len() / STEP + 1);
    for c in pcm.chunks(STEP) {
        if cancel.is_some_and(|c| c.load(Relaxed)) { return Ok(Default::default()) }
        let mut x = [0.0; STEP];
        x[..c.len()].copy_from_slice(c);
        let p = vad.chunk(&mut state, &x);
        on = p > 0.4 || (on && p > 0.2);
        speech.push(on);
    }
    let (mut out, mut line, mut words) = (String::new(), 0, Vec::new());
    let pieces = cut(&speech);
    for &(a, b, pause) in &pieces {
        let mut t = Transcription::new(m, lang.code(), DEFAULT_BEAM)?;
        t.set_context_phrases(&phrases(vocab), WORDS);
        t.push(&pcm[a * STEP..(b * STEP).min(pcm.len())]);
        t.finish();
        let mut piece: Vec<Word> = t.flatten().collect();
        // "..." only says that the piece stops inside a sentence
        if let Some(w) = piece.last_mut() { w.text.truncate(w.text.trim_end_matches("...").trim_end_matches('…').len()) }
        piece.retain(|w| !w.text.trim().is_empty());
        if !piece.is_empty() {
            for mut w in piece {
                if !w.join && !out.is_empty() && !out.ends_with('\n') { out.push(' ') }
                out.push_str(&w.text);
                let at = (a * STEP) as f32 / RATE as f32;
                (w.start, w.end) = (w.start + at, w.end + at);
                words.push(w);
            }
            if paragraphs && pause * STEP > RATE * 3 / 2 && out.len() - line > 400 && out.ends_with(['.', '?', '!', '؟']) {
                out.push_str("\n\n");
                line = out.len();
            }
        }
        PROGRESS.store((b * 1000 / speech.len()) as u32, Relaxed);
        if cancel.is_some_and(|c| c.load(Relaxed)) { break }
    }
    Ok((out, words))
}

/// Realtime: types words as they become certain. None: aborted.
pub fn listen(m: &Models, lang: Lang, (rules, vocab): (Rules, &Vocab), rx: &Receiver<Msg>, ended: &mut bool, debug: &mut Option<Vec<f32>>, type_text: &impl Fn(&str), heard: &impl Fn(String)) -> Result<Option<String>, String> {
    let mut s = Session::new(m, lang.code(), Options::default())?;
    s.set_context_phrases(&phrases(vocab), WORDS);
    let mut format = Formatter::new(rules, vocab);
    let (mut live, mut gain, mut all) = (Live::default(), Gain::new(), String::new());
    let mut handle = |events, finished| {
        let (text, show) = live.on(events, finished);
        if let Some(s) = show { heard(s) }
        let text = format.feed(&text, finished);
        if !text.is_empty() { type_text(&text); all.push_str(&text) }
    };
    loop {
        // on a slow computer audio piles up while it thinks: take all of it at once
        let mut next = Some(rx.recv().unwrap_or(Msg::Abort));
        let mut pcm = Vec::new();
        while let Some(Msg::Audio(mut x)) = next {
            if let Some(d) = debug { d.extend(&x) }
            gain.apply(&mut x);
            pcm.extend(x);
            next = rx.try_recv().ok();
        }
        if !pcm.is_empty() { handle(s.push(&pcm), false) }
        match next {
            None => {}
            Some(Msg::Finish) => {
                *ended = true;
                handle(s.finish(), true);
                return Ok(Some(all));
            }
            Some(_) => {
                *ended = true;
                return Ok(None);
            }
        }
    }
}

/// Writes the text of an audio file (and its subtitles) next to it, or to Documents if that folder is read-only.
/// Returns the file to show: the subtitles if they were asked for, else the text. None: cancelled.
fn convert(m: &Models, lang: Lang, path: &Path, subtitles: bool, rules: Rules, vocab: &Vocab, cancel: &AtomicBool) -> Result<Option<PathBuf>, String> {
    let rules = Rules { commands: false, ..rules }; // nobody dictates in a recording
    let pcm = crate::media::read(path, cancel)?;
    let (text, words) = transcribe(m, lang, pcm, vocab, true, Some(cancel))?;
    if cancel.load(Relaxed) { return Ok(None) }
    if text.trim().is_empty() { return Err(tf!("در این فایل گفتاری پیدا نشد.\n{}", "No speech was found in this file.\n{}", path.display())) }
    let text = format(text.trim(), rules, vocab);
    let text = if cfg!(windows) { text.replace('\n', "\r\n") } else { text };
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let documents = PathBuf::from(std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default()).join("Documents");
    let mut error = String::new();
    for dir in [path.parent().unwrap_or(Path::new("")).to_path_buf(), documents] {
        for k in 1..1000 {
            let name = if k == 1 { name.to_string() } else { format!("{name} ({k})") };
            let (to, sub) = (dir.join(format!("{name}.txt")), dir.join(format!("{name}.srt")));
            if subtitles && sub.exists() { continue }
            match std::fs::File::create_new(&to) { // never over an existing file
                Ok(mut f) => {
                    f.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
                    if subtitles { std::fs::File::create_new(&sub).and_then(|mut f| f.write_all(srt(&words, rules, vocab).as_bytes())).map_err(|e| e.to_string())? }
                    return Ok(Some(if subtitles { sub } else { to }));
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => { error = e.to_string(); break }
            }
        }
    }
    Err(tf!("فایل متن ذخیره نشد: {error}", "The text file could not be saved: {error}"))
}

/// Collects one recording. None: aborted.
fn collect(rx: &Receiver<Msg>) -> Option<Vec<f32>> {
    let mut all = Vec::new();
    loop {
        match rx.recv() {
            Ok(Msg::Audio(pcm)) => all.extend(pcm),
            Ok(Msg::Finish) => return Some(all),
            _ => return None,
        }
    }
}

pub fn run(rx: Receiver<Msg>, debug: bool, type_text: impl Fn(&str), report: impl Fn(Outcome)) {
    let mut lang = Lang::Fa;
    let mut models: Result<Models, String> = Err("model not loaded".into());
    while let Ok(msg) = rx.recv() {
        match msg {
            Msg::Load(l) => {
                lang = l;
                drop(std::mem::replace(&mut models, Err(String::new()))); // free the old model first
                models = load(l);
            }
            Msg::Files { files, srt, rules, cancel } => {
                let (mut saved, mut errors, vocab) = (vec![], vec![], vocab());
                for (i, path) in files.iter().enumerate() {
                    PROGRESS.store(0, Relaxed);
                    FILE.store(i as u32 + 1, Relaxed);
                    let r = match &models {
                        Ok(m) => catch_unwind(AssertUnwindSafe(|| convert(m, lang, path, srt, rules, &vocab, &cancel)))
                            .unwrap_or_else(|_| Err(tf!("خطای داخلی در تشخیص گفتار\n{}", "Internal error in speech recognition\n{}", path.display()))),
                        Err(e) => Err(e.clone()),
                    };
                    match r {
                        Ok(Some(p)) => saved.push(p),
                        Ok(None) => break,
                        Err(e) => errors.push(e),
                    }
                }
                report(Outcome::Files(saved, errors));
            }
            Msg::Start { live: true, rules } => {
                let vocab = vocab();
                let (mut ended, mut audio) = (false, debug.then(Vec::new));
                let r = match &models {
                    Ok(m) => catch_unwind(AssertUnwindSafe(|| listen(m, lang, (rules, &vocab), &rx, &mut ended, &mut audio, &type_text, &|s| report(Outcome::Heard(s)))))
                        .unwrap_or_else(|_| Err(t!("خطای داخلی در تشخیص گفتار", "Internal error in speech recognition").into())),
                    Err(e) => Err(e.clone()),
                };
                while !ended { ended = !matches!(rx.recv(), Ok(Msg::Audio(_))) } // after an error, skip the rest
                if let Some(pcm) = audio { crate::shared::save_debug(&pcm, &format!("{lang:?} realtime, audio {:.1}s: {r:?}", pcm.len() as f32 / 16000.0)) }
                match r {
                    Ok(None) => {}
                    Ok(Some(s)) => report(if s.is_empty() { Outcome::Nothing } else { Outcome::Typed(s) }),
                    Err(e) => report(Outcome::Error(e)),
                }
            }
            Msg::Start { live: false, rules } => {
                let Some(pcm) = collect(&rx) else { continue };
                let vocab = vocab();
                let (debug, secs, t) = (debug.then(|| pcm.clone()), pcm.len() as f32 / 16000.0, Instant::now());
                let r = match &models {
                    Ok(m) => catch_unwind(AssertUnwindSafe(|| transcribe(m, lang, pcm, &vocab, false, None).map(|r| r.0)))
                        .unwrap_or_else(|_| Err(t!("خطای داخلی در تشخیص گفتار", "Internal error in speech recognition").into())),
                    Err(e) => Err(e.clone()),
                };
                if let Some(pcm) = debug { crate::shared::save_debug(&pcm, &format!("{lang:?}, audio {secs:.1}s, decode {:.2?}: {r:?}", t.elapsed())) }
                match r {
                    Ok(s) if s.trim().is_empty() => report(Outcome::Nothing),
                    Ok(s) => {
                        let s = Formatter::new(rules, &vocab).feed(&s, true);
                        type_text(&s);
                        report(Outcome::Typed(s));
                    }
                    Err(e) => report(Outcome::Error(e)),
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn speech(runs: &[(bool, usize)]) -> Vec<bool> { runs.iter().flat_map(|&(s, n)| vec![s; n]).collect() }

    #[test]
    fn pieces_cover_all_speech_once_and_stay_short() {
        assert!(cut(&speech(&[(false, 100)])).is_empty() && cut(&[]).is_empty());
        for runs in [
            vec![(false, 20), (true, 50), (false, 40), (true, 60)],
            vec![(true, 200), (false, 10), (true, 150), (false, 8), (true, 150), (false, 50)],
            vec![(true, 1000), (false, 10), (true, 40)],
            [(true, 40), (false, 9)].repeat(40),
        ] {
            let s = speech(&runs);
            let p = cut(&s);
            assert_eq!(p[0].0, 0);
            assert!(p.windows(2).all(|w| w[0].1 == w[1].0 && w[0].0 < w[0].1));
            let end = p.last().unwrap().1;
            assert!(end <= s.len() && !s[end..].contains(&true), "{runs:?} {p:?}");
            assert!(p[1..].iter().all(|x| !s[x.0]), "a cut inside speech: {p:?}");
            if runs.len() > 10 { assert!(p.len() > 3 && p.iter().all(|x| x.1 - x.0 < LONG + 60), "{p:?}") }
        }
    }
}
