//! The small text panel over the button. Clicks go through it; it never takes the focus.
use crate::win::*;
use std::cell::RefCell;
use std::ptr::{null, null_mut};

thread_local!(static TEXT: RefCell<Vec<u16>> = const { RefCell::new(Vec::new()) });

pub struct Bubble { hwnd: H, shown: String }

fn font(dpi: i32) -> H { unsafe { CreateFontW(-15 * dpi / 96, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr()) } }

/// Draws (or with 0x400 measures) the text: wrapped, right-to-left if it has Persian letters.
fn text(dc: H, r: &mut Rect, dpi: i32, extra: u32) {
    TEXT.with_borrow(|t| unsafe {
        if t.is_empty() { return } // painted once before it has text; DrawText reads even an empty string's pointer
        let rtl = t.iter().any(|c| (0x600..0x700).contains(c));
        let (f, n) = (font(dpi), t.len() as i32);
        let old = SelectObject(dc, f);
        DrawTextW(dc, t.as_ptr(), n, r, 0x810 | extra | if rtl { 0x2_0002 } else { 0 }); // no prefix, word break
        SelectObject(dc, old);
        DeleteObject(f);
    })
}

unsafe extern "system" fn proc_(h: H, m: u32, w: usize, l: isize) -> isize {
    if m != 0x000F { return unsafe { DefWindowProcW(h, m, w, l) } } // WM_PAINT
    unsafe {
        let mut p: PaintStruct = std::mem::zeroed();
        let dc = BeginPaint(h, &mut p);
        let mut r = Rect::default();
        GetClientRect(h, &mut r);
        let bg = CreateSolidBrush(0x0054_3321); // the button's dark blue
        FillRect(dc, &r, bg);
        DeleteObject(bg);
        SetTextColor(dc, 0x00FF_FFFF);
        SetBkMode(dc, 1);
        let dpi = GetDpiForWindow(h).max(96) as i32;
        let pad = 12 * dpi / 96;
        r = Rect { l: pad, t: pad * 2 / 3, r: r.r - pad, b: r.b };
        text(dc, &mut r, dpi, 0);
        EndPaint(h, &p);
    }
    0
}

impl Bubble {
    pub fn new() -> Bubble {
        unsafe {
            let class = wide("VoiceTyperBubble");
            RegisterClassW(&WndClass { style: 0, proc_, cls_extra: 0, wnd_extra: 0, inst: null_mut(), icon: null_mut(),
                cursor: null_mut(), brush: null_mut(), menu: null(), name: class.as_ptr() });
            // layered, topmost, tool window, never activated, transparent to the mouse
            let hwnd = CreateWindowExW(0x0808_00A8, class.as_ptr(), class.as_ptr(), 0x8000_0000, 0, 0, 10, 10, null_mut(), null_mut(), null_mut(), null_mut());
            SetLayeredWindowAttributes(hwnd, 0, 240, 2);
            Bubble { hwnd, shown: String::new() }
        }
    }

    pub fn show(&mut self, button: H, s: &str) {
        if s == self.shown { return }
        if s.is_empty() { return self.hide() }
        self.shown = s.into();
        TEXT.set(s.encode_utf16().collect());
        unsafe {
            let mut b = Rect::default();
            GetWindowRect(button, &mut b);
            let dpi = GetDpiForWindow(button).max(96) as i32;
            let (pad, max, gap) = (12 * dpi / 96, 380 * dpi / 96, 4 * dpi / 96);
            let mut r = Rect { l: 0, t: 0, r: max - 2 * pad, b: 0 };
            let dc = CreateCompatibleDC(null_mut());
            text(dc, &mut r, dpi, 0x400);
            DeleteDC(dc);
            let (w, h) = (r.r - r.l + 2 * pad + 2, r.b - r.t + pad * 4 / 3);
            let mut mi = MonitorInfo { size: size_of::<MonitorInfo>() as u32, monitor: b, work: b, flags: 0 };
            GetMonitorInfoW(MonitorFromRect(&b, 2), &mut mi);
            let x = ((b.l + b.r - w) / 2).min(mi.work.r - w - gap).max(mi.work.l + gap);
            let y = if b.t - h - gap >= mi.work.t { b.t - h - gap } else { b.b + gap };
            SetWindowRgn(self.hwnd, CreateRoundRectRgn(0, 0, w + 1, h + 1, pad, pad), 0); // the window owns the region
            SetWindowPos(self.hwnd, -1isize as H, x, y, w, h, 0x50); // no activate, show
            InvalidateRect(self.hwnd, null(), 0);
        }
    }

    pub fn hide(&mut self) {
        self.shown.clear();
        unsafe { ShowWindow(self.hwnd, 0) };
    }
}
