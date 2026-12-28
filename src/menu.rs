//! Pop-up menus drawn in the program's font. Windows runs them as usual (keyboard, submenus); only the items are drawn here.
use crate::win::*;
use std::cell::RefCell;
use std::ptr::null_mut;

/// Begins with what screen readers look for behind a drawn item (MSAAMENUINFO).
#[repr(C)]
struct Entry { sign: u32, len: u32, text: *const u16, own: Vec<u16>, line: bool }

thread_local!(static ENTRIES: RefCell<Vec<Box<Entry>>> = const { RefCell::new(Vec::new()) });

/// An empty menu. The items of all menus live until `clear`.
pub fn new() -> H {
    unsafe {
        let m = CreatePopupMenu();
        // white, and no column for check marks: they are drawn here
        SetMenuInfo(m, &MenuInfo { size: size_of::<MenuInfo>() as u32, mask: 0x12, style: 0x8000_0000, max: 0, back: GetStockObject(0), help: 0, data: 0 });
        m
    }
}
fn insert(m: H, id: usize, text: &str, state: u32, sub: H) {
    let own = wide(text);
    let e = Box::new(Entry { sign: 0xAA0D_F00D, len: own.len() as u32 - 1, text: own.as_ptr(), line: text.is_empty(), own });
    let name = wide(&text.replace('&', "&&"));
    let info = MenuItem {
        size: size_of::<MenuItem>() as u32, mask: 0x127 | if e.line { 0 } else { 0x40 }, ty: 0x100 | if e.line { 0x800 } else { 0 }, state, id: id as u32,
        sub, on: null_mut(), off: null_mut(), data: &raw const *e as usize, text: name.as_ptr(), len: 0, bitmap: null_mut(),
    };
    unsafe { InsertMenuItemW(m, u32::MAX, 1, &info) };
    ENTRIES.with_borrow_mut(|v| v.push(e));
}
pub fn add(m: H, id: usize, text: &str, check: bool, enabled: bool) { insert(m, id, text, if check { 8 } else { 0 } | if enabled { 0 } else { 3 }, null_mut()) }
pub fn line(m: H) { insert(m, 0, "", 3, null_mut()) }
pub fn sub(m: H, s: H, text: &str) { insert(m, 0, text, 0, s) }

/// Shows the menu and returns the command chosen, or 0; the menu is gone then.
pub fn track(m: H, flags: u32, at: Point, owner: H) -> usize {
    unsafe {
        let cmd = TrackPopupMenu(m, flags | 0x180, at.x, at.y, 0, owner, null_mut()); // return the command, no notify
        DestroyMenu(m); // and its submenus
        ENTRIES.take();
        cmd as usize
    }
}

/// For the owner's window procedure: measures and draws the items. False: the message is not about them.
pub fn message(h: H, m: u32, l: isize) -> bool {
    let data = match m {
        0x2C => unsafe { (*(l as *const MeasureItem)).data },
        0x2B => unsafe { (*(l as *const DrawItem)).data },
        _ => return false,
    };
    ENTRIES.with_borrow(|v| {
        let Some(e) = v.iter().find(|e| &raw const ***e as usize == data) else { return false };
        let dpi = unsafe { GetDpiForWindow(h) }.max(96) as i32;
        let px = |n: i32| n * dpi / 96;
        unsafe {
            if m == 0x2C { measure(&mut *(l as *mut MeasureItem), e, &px) } else { draw(&*(l as *const DrawItem), e, &px) }
        }
        true
    })
}

unsafe fn measure(i: &mut MeasureItem, e: &Entry, px: &dyn Fn(i32) -> i32) {
    if e.line { (i.w, i.h) = (0, px(9) as u32); return }
    unsafe {
        let (dc, f) = (CreateCompatibleDC(null_mut()), crate::font::ui(px(14), false));
        let old = SelectObject(dc, f);
        let mut r = Rect::default();
        DrawTextW(dc, e.own.as_ptr(), -1, &mut r, 0xC20); // measure, one line, no prefix
        SelectObject(dc, old);
        DeleteObject(f);
        DeleteDC(dc);
        (i.w, i.h) = ((r.r + px(62)) as u32, px(31) as u32);
    }
}

unsafe fn draw(i: &DrawItem, e: &Entry, px: &dyn Fn(i32) -> i32) {
    unsafe {
        let (dc, r) = (i.dc, i.rect);
        FillRect(dc, &r, GetStockObject(0));
        if e.line {
            let b = CreateSolidBrush(0x00EF_E6E1);
            let y = (r.t + r.b) / 2;
            FillRect(dc, &Rect { l: r.l + px(10), t: y, r: r.r - px(10), b: y + 1 }, b);
            DeleteObject(b);
            return;
        }
        let off = i.state & 6 != 0;
        if i.state & 1 != 0 && !off {
            let (b, rgn) = (CreateSolidBrush(0x00FB_EEE6), CreateRoundRectRgn(0, 0, r.r - r.l - px(6), r.b - r.t - px(2), px(8), px(8)));
            // regions are in device pixels, where a mirrored menu runs the other way: move the drawing, not the region
            OffsetRgn(rgn, r.l + px(3), r.t + px(1));
            FillRgn(dc, rgn, b);
            DeleteObject(rgn);
            DeleteObject(b);
        }
        // a mirrored menu (right-to-left) starts at the right and reads right-to-left by itself
        let mirrored = GetLayout(dc) & 1 != 0;
        let persian = e.own.iter().find(|&&c| c > 0xFF || (c as u8).is_ascii_alphabetic()).is_some_and(|c| (0x600..0x700).contains(c));
        SetBkMode(dc, 1);
        let text = |f: H, s: *const u16, mut a: Rect, color: u32, flags: u32| {
            let old = SelectObject(dc, f);
            SetTextColor(dc, color);
            DrawTextW(dc, s, -1, &mut a, 0x924 | flags); // one line, centered, no prefix, no clipping
            SelectObject(dc, old);
            DeleteObject(f);
        };
        let color = if off { 0x00B4_A9A0 } else { 0x0033_231A };
        if i.state & 8 != 0 { text(crate::font::icons(px(13)), [0xE73E, 0].as_ptr(), Rect { l: r.l, r: r.l + px(36), ..r }, 0x00CC_631F, 1) }
        text(crate::font::ui(px(14), false), e.own.as_ptr(), Rect { l: r.l + px(36), r: r.r - px(20), ..r }, color, if persian != mirrored { 0x2_0000 } else { 0 });
    }
}
