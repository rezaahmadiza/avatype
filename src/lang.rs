//! The language of the windows: Persian, or English. (What is spoken is `asr::Lang`.)
use crate::win::*;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static ENGLISH: AtomicBool = AtomicBool::new(false);
pub fn english() -> bool { ENGLISH.load(Relaxed) }
pub fn set(english: bool) { ENGLISH.store(english, Relaxed) }

/// `t!("Persian", "English")`: the text in the language of the windows.
macro_rules! t { ($fa:literal, $en:literal) => { if $crate::lang::english() { $en } else { $fa } }; }
/// The same for `format!`.
macro_rules! tf { ($fa:literal, $en:literal $($a:tt)*) => { if $crate::lang::english() { format!($en $($a)*) } else { format!($fa $($a)*) } }; }
pub(crate) use {t, tf};

/// For the first start: Persian for who has a Persian keyboard, a Persian Windows, or lives in Iran.
pub fn guess_english() -> bool {
    let persian = |id: usize| id & 0x3FF == 0x29;
    let mut keyboards = [0usize; 32];
    unsafe {
        let n = GetKeyboardLayoutList(32, keyboards.as_mut_ptr()).clamp(0, 32) as usize;
        !(keyboards[..n].iter().any(|&k| persian(k)) || persian(GetUserDefaultUILanguage() as usize) || GetUserGeoID(16) == 116)
    }
}
