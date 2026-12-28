//! The font of all windows: Vazirmatn, carried in the program and seen only by it.
use crate::win::*;
use std::ptr::null_mut;
use std::sync::OnceLock;

/// `size` in pixels. Without the font (Windows refused it), the one of Windows.
pub fn ui(size: i32, bold: bool) -> H {
    static LOADED: OnceLock<bool> = OnceLock::new();
    let ok = *LOADED.get_or_init(|| [&include_bytes!("../fonts/Vazirmatn-Regular.ttf")[..], include_bytes!("../fonts/Vazirmatn-SemiBold.ttf")].iter().all(|f| {
        let mut n = 0u32;
        !unsafe { AddFontMemResourceEx(f.as_ptr().cast(), f.len() as u32, null_mut(), &mut n) }.is_null()
    }));
    match (ok, bold) {
        (true, false) => named(size, 400, "Vazirmatn"),
        (true, true) => named(size, 600, "Vazirmatn SemiBold"),
        (false, _) => named(size, if bold { 600 } else { 400 }, "Segoe UI"),
    }
}

pub fn icons(size: i32) -> H { named(size, 400, "Segoe MDL2 Assets") }

fn named(size: i32, weight: i32, face: &str) -> H {
    unsafe { CreateFontW(-size, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, wide(face).as_ptr()) }
}
