//! A plain right-to-left window of texts, check boxes and buttons: "about", and the installer's pages.
use crate::win::*;
use std::cell::Cell;
use std::ptr::{null, null_mut};

pub enum Item<'a> {
    /// The program's icon with a large title
    Title(&'a str),
    Text(&'a str),
    /// Text, and an address that opens in the browser
    Link(&'a str, &'a str),
    Check(&'a str, bool),
    /// Who made it, with a heart
    Credit,
}
use Item::*;

thread_local! {
    static OPEN: Cell<H> = const { Cell::new(null_mut()) };
    static ANSWER: Cell<Option<usize>> = const { Cell::new(None) };
}
const BUTTON: usize = 100;
const LINK: usize = 50;

/// "By ... with (heart) for ...", in red and black.
fn credit(h: H, i: &DrawItem) {
    unsafe {
        let dpi = GetDpiForWindow(h).max(96) as i32;
        let (text, heart) = (crate::font::ui(14 * dpi / 96, false), crate::font::icons(14 * dpi / 96));
        let [before, after] = crate::about::credit();
        SetBkMode(i.dc, 1);
        let mut r = i.rect;
        for (font, s, color) in [(text, before, 0), (heart, crate::about::HEART, 0x003F_28E5), (text, after, 0)] {
            let old = SelectObject(i.dc, font);
            SetTextColor(i.dc, color);
            // the window is mirrored for Persian, and then reads right-to-left by itself
            let (s, mut n) = (wide(s), r);
            DrawTextW(i.dc, s.as_ptr(), -1, &mut n, 0xC20);
            DrawTextW(i.dc, s.as_ptr(), -1, &mut r, 0x924);
            r.l += n.r - n.l + 6 * dpi / 96;
            SelectObject(i.dc, old);
        }
        DeleteObject(text);
        DeleteObject(heart);
    }
}

unsafe extern "system" fn proc_(h: H, m: u32, w: usize, l: isize) -> isize {
    unsafe {
        match m {
            0x0010 => ANSWER.set(Some(0)), // WM_CLOSE
            0x0111 => match w & 0xFFFF {
                2 => ANSWER.set(Some(0)), // Esc
                id if id >= BUTTON => ANSWER.set(Some(id - BUTTON + 1)),
                _ => {}
            },
            0x004E => { // WM_NOTIFY: a link clicked, or Enter on it
                let n = &*(l as *const NotifyLink);
                if n.id == LINK && (n.code == -2 || n.code == -4) { ShellExecuteW(null_mut(), null(), n.url.as_ptr(), null(), null(), 1); }
            }
            0x002B => credit(h, &*(l as *const DrawItem)),
            0x0138 => return GetStockObject(0) as isize, // WM_CTLCOLORSTATIC: white
            _ => return DefWindowProcW(h, m, w, l),
        }
        0
    }
}

/// Long paths have no place where a line can end: gives them some, after a folder if possible.
pub fn breakable(s: &str) -> String {
    const MAX: usize = 48;
    s.split_inclusive(char::is_whitespace).map(|word| {
        let (mut rest, mut out) = (word.chars().collect::<Vec<_>>(), String::new());
        while rest.len() > MAX {
            let at = rest[..MAX].iter().rposition(|&c| c == '\\' || c == '/').map_or(MAX, |i| i + 1);
            out.extend(rest.drain(..at));
            out.push('\n');
        }
        out.extend(rest);
        out
    }).collect()
}

/// Whether a window is open.
pub fn busy() -> bool { !OPEN.get().is_null() }

/// Shows the window until a button is pressed: its number from 1 (0: closed), and the check boxes. If one is open
/// already, brings that to the front.
pub fn show(caption: &str, items: &[Item], buttons: &[&str]) -> (usize, Vec<bool>) {
    unsafe {
        if !OPEN.get().is_null() {
            SetForegroundWindow(OPEN.get());
            return (0, Vec::new());
        }
        InitCommonControlsEx(&[8, 0x8000 | 0x4000]); // links, standard controls
        let (inst, class) = (GetModuleHandleW(null()), wide("AvaTypePanel"));
        RegisterClassW(&WndClass { style: 0, proc_, cls_extra: 0, wnd_extra: 0, inst, icon: LoadIconW(inst, 1 as *const u16),
            cursor: LoadCursorW(null_mut(), 32512 as *const u16), brush: GetStockObject(0), menu: null(), name: class.as_ptr() });
        const STYLE: u32 = 0x00C8_0000; // caption, close button
        let english = crate::lang::english();
        let ex: u32 = 0x0001_0000 | 8 | if english { 0 } else { 0x0040_0000 }; // on top, mirrored for right-to-left
        let win = CreateWindowExW(ex, class.as_ptr(), wide(caption).as_ptr(), STYLE, 0, 0, 100, 100, null_mut(), null_mut(), inst, null_mut());
        if win.is_null() { return (0, Vec::new()) }
        OPEN.set(win);
        ANSWER.set(None);

        let dpi = GetDpiForWindow(win).max(96) as i32;
        let px = |n: i32| n * dpi / 96;
        let (normal, large) = (crate::font::ui(px(14), false), crate::font::ui(px(22), true));
        let (width, pad) = (px(500), px(24));
        let dc = CreateCompatibleDC(null_mut());
        let measure = |f: H, s: &str, w: i32| {
            let mut r = Rect { l: 0, t: 0, r: w, b: 0 };
            let old = SelectObject(dc, f);
            DrawTextW(dc, wide(s).as_ptr(), -1, &mut r, 0xC10 | if english { 0 } else { 0x2_0000 }); // measure: wrapped, no prefix
            SelectObject(dc, old);
            (r.r - r.l, r.b - r.t)
        };
        let control = |class: &str, s: &str, style: u32, id: usize, f: H, x: i32, y: i32, w: i32, h: i32| {
            let c = CreateWindowExW(0, wide(class).as_ptr(), wide(s).as_ptr(), 0x5000_0000 | style, x, y, w, h, win, id as H, inst, null_mut());
            SendMessageW(c, 0x30, f as usize, 1);
            c
        };
        let (mut y, inner) = (pad, width - 2 * pad);
        let mut checks = Vec::new();
        for item in items {
            match item {
                Title(s) => {
                    let n = px(56);
                    let c = control("Static", "", 3, 0, normal, pad, y, n, n);
                    SendMessageW(c, 0x170, LoadImageW(inst, 1 as *const u16, 1, n, n, 0) as usize, 0);
                    let h = measure(large, s, inner - n - px(16)).1;
                    control("Static", s, 0x80, 0, large, pad + n + px(16), y + (n - h) / 2, inner - n - px(16), h);
                    y += n + px(14);
                }
                Text(s) => {
                    let h = measure(normal, s, inner).1;
                    control("Static", s, 0x80, 0, normal, pad, y, inner, h);
                    y += h + px(12);
                }
                Link(s, url) => {
                    let name = url.trim_start_matches("https://");
                    let h = measure(normal, &format!("{s} {name}"), inner).1 + px(4);
                    control("SysLink", &format!("{s} <a href=\"{url}\">{name}</a>"), 0x1_0000, LINK, normal, pad, y, inner, h);
                    y += h + px(12);
                }
                Credit => {
                    let [before, after] = crate::about::credit();
                    control("Static", &format!("{before} \u{2764} {after}"), 0xD, 0, normal, pad, y, inner, px(26)); // drawn by `credit`
                    y += px(36);
                }
                Check(s, on) => {
                    let c = control("Button", s, 0x1_0003, 0, normal, pad, y, inner, px(24));
                    SendMessageW(c, 0xF1, *on as usize, 0);
                    checks.push(c);
                    y += px(30);
                }
            }
        }
        y += px(8);
        // the main button first, on the far side
        let mut x = width - pad;
        for (i, s) in buttons.iter().enumerate().rev() {
            let w = (measure(normal, s, inner).0 + px(36)).max(px(96));
            x -= w;
            let b = control("Button", s, 0x1_0000 | (i == 0) as u32, BUTTON + i, normal, x, y, w, px(32));
            if i == 0 { SetFocus(b); }
            x -= px(10);
        }
        DeleteDC(dc);
        y += px(32) + pad;

        let mut r = Rect { l: 0, t: 0, r: width, b: y };
        AdjustWindowRectExForDpi(&mut r, STYLE, 0, ex, dpi as u32);
        let (w, h) = (r.r - r.l, r.b - r.t);
        let mut at = Rect::default();
        GetWindowRect(win, &mut at);
        let mut mi = MonitorInfo { size: size_of::<MonitorInfo>() as u32, monitor: at, work: at, flags: 0 };
        GetMonitorInfoW(MonitorFromRect(&at, 1), &mut mi);
        SetWindowPos(win, null_mut(), (mi.work.l + mi.work.r - w) / 2, ((mi.work.t + mi.work.b - h) / 2).max(mi.work.t), w, h, 4);
        ShowWindow(win, 5);
        SetForegroundWindow(win);

        let mut msg: Msg = std::mem::zeroed();
        while ANSWER.get().is_none() {
            if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                PostQuitMessage(0); // the program is closing: tell its main loop too
                break;
            }
            if IsDialogMessageW(win, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let checked = checks.iter().map(|&c| SendMessageW(c, 0xF0, 0, 0) == 1).collect();
        DestroyWindow(win);
        OPEN.set(null_mut());
        DeleteObject(normal);
        DeleteObject(large);
        (ANSWER.get().unwrap_or(0), checked)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn long_paths_get_line_ends() {
        let t = super::breakable;
        assert_eq!(t("یک متن کوتاه\nC:\\a\\b.mp3"), "یک متن کوتاه\nC:\\a\\b.mp3");
        let long = format!("خطا:\nC:\\{}\\{}\\c.mp3", "a".repeat(30), "b".repeat(30));
        assert_eq!(t(&long), format!("خطا:\nC:\\{}\\\n{}\\c.mp3", "a".repeat(30), "b".repeat(30)));
        assert!(t(&"x".repeat(200)).lines().all(|l| l.len() <= 48));
    }
}
