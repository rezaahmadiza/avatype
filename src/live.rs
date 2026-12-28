//! Realtime dictation: turns the streaming session's changing guesses into words that are safe to type.
//!
//! Typed words are never taken back (a Backspace could eat the user's own text if they moved the caret), so an open
//! word is typed only once two different full-context decodes agree on it and more words follow it.
use tinyasr::{Event, Word};

/// Open words this close to the end may still change.
const HOLD: usize = 2;

#[derive(Default)]
pub struct Live {
    committed: Vec<Word>,
    open: Vec<Word>,
    before: Vec<Word>, // committed + open words of the previous, different decode
    typed: usize,      // how many words are typed, and the last two of them
    last: Vec<Word>,
}

fn norm(s: &str) -> String { s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() }

impl Live {
    /// Takes events; returns the text to type now (each word followed by a space) and the text to show.
    pub fn on(&mut self, events: Vec<Event>, finished: bool) -> (String, Option<String>) {
        let (mut out, mut show) = (String::new(), None);
        for e in events {
            match e {
                Event::Commit(w) => {
                    self.committed.extend(w);
                    self.open.clear();
                    self.release(self.committed.len(), &mut out, None);
                }
                Event::Partial { open, tail } => {
                    if open != self.open {
                        self.open = open;
                        let all: Vec<Word> = self.committed.iter().chain(&self.open).cloned().collect();
                        let same = all.iter().zip(&self.before).take_while(|(a, b)| a.text == b.text).count();
                        self.release(same.min(all.len().saturating_sub(HOLD)), &mut out, Some(&all));
                        self.before = all;
                    }
                    let words: Vec<&Word> = self.committed.iter().rev().take(20).rev().chain(&self.open).chain(&tail).collect();
                    show = Some(words[words.len().saturating_sub(24)..].iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "));
                }
                _ => {}
            }
        }
        if finished { self.release(self.committed.len(), &mut out, None) }
        (out, show)
    }

    /// Types the words before `end` that are not typed yet.
    fn release(&mut self, end: usize, out: &mut String, all: Option<&[Word]>) {
        let committed = std::mem::take(&mut self.committed);
        let all = all.unwrap_or(&committed);
        let from = self.resume(all);
        for w in all.get(from..end).unwrap_or(&[]) {
            if w.join && out.ends_with(' ') { out.pop(); }
            out.push_str(&w.text);
            out.push(' ');
            self.last.push(w.clone());
        }
        if self.last.len() > 2 { self.last.drain(..self.last.len() - 2); }
        if end > from { self.typed = end }
        self.committed = committed;
    }

    /// Where the untyped words start. A later decode may have split or merged typed words, so look for the last
    /// typed ones around their old place, and failing that go by time.
    fn resume(&self, all: &[Word]) -> usize {
        let Some(last) = self.last.last() else { return 0 };
        let is = |i: usize, w: &Word| all.get(i).is_some_and(|a| norm(&a.text) == norm(&w.text) && (a.start - w.start).abs() < 1.0);
        for off in [0isize, -1, 1, -2, 2, -3, 3] {
            if let Some(i) = self.typed.checked_add_signed(off).filter(|&i| i > 0) && is(i - 1, last) { return i }
        }
        all.iter().position(|w| (w.start + w.end) / 2.0 > last.end).unwrap_or(all.len())
    }
}

/// Raises a quiet microphone to a normal level as it comes in, from the loudest sound of the last few seconds.
pub struct Gain { peaks: std::collections::VecDeque<f32>, gain: f32 }
impl Gain {
    pub fn new() -> Gain { Gain { peaks: Default::default(), gain: 0.0 } }
    pub fn apply(&mut self, pcm: &mut [f32]) {
        self.peaks.push_back(pcm.iter().fold(0.0, |m, x| x.abs().max(m)));
        if self.peaks.len() > 80 { self.peaks.pop_front(); }
        let peak = self.peaks.iter().copied().fold(0.0, f32::max);
        let want = (0.4 / peak.max(1e-6)).clamp(1.0, 60.0);
        // down at once (no clipping), up slowly (no pumping)
        self.gain = if self.gain == 0.0 || want < self.gain { want } else { self.gain + (want - self.gain) * 0.05 };
        pcm.iter_mut().for_each(|x| *x = (*x * self.gain).clamp(-1.0, 1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ws(s: &str) -> Vec<Word> {
        s.split(' ').enumerate().map(|(i, t)| Word { text: t.into(), start: i as f32, end: i as f32 + 0.8, join: false }).collect()
    }
    fn part(s: &str) -> Vec<Event> { vec![Event::Partial { open: ws(s), tail: vec![] }] }

    #[test]
    fn types_only_what_two_decodes_agree_on() {
        let mut l = Live::default();
        assert_eq!(l.on(part("a b c"), false).0, "");
        assert_eq!(l.on(part("a b c"), false).0, ""); // the same decode shown again proves nothing
        assert_eq!(l.on(part("a b x d e"), false).0, "a b ");
        assert_eq!(l.on(part("a b x d f g"), false).0, "x d ");
        assert_eq!(l.on(vec![Event::Commit(ws("a b x d f g."))], true).0, "f g. ");
        assert_eq!(l.on(vec![], true).0, "");
    }

    #[test]
    fn a_changed_typed_word_is_not_typed_twice() {
        let mut l = Live::default();
        l.on(part("one two three four"), false);
        assert_eq!(l.on(part("one two three four five"), false).0, "one two three ");
        assert_eq!(l.on(vec![Event::Commit(ws("One, too three four five."))], false).0, "four five. ");
        let mut l = Live::default();
        l.on(part("one two three four"), false);
        l.on(part("one two three four five"), false);
        assert_eq!(l.on(vec![Event::Commit(ws("one two tree four five."))], false).0, "four five. ");
    }
}
