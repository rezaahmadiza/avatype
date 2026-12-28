//! The few Win32 declarations the app needs (no external crates).
#![allow(non_snake_case)]
use std::ffi::c_void;
pub type H = *mut c_void;

#[repr(C)] pub struct Guid(pub u32, pub u16, pub u16, pub [u8; 8]);

macro_rules! call {
    ($c:expr, $slot:expr, fn($($t:ty),*) $(, $a:expr)*) => {{
        let p = $c.0;
        let f: unsafe extern "system" fn(H $(, $t)*) -> i32 = std::mem::transmute(*(*(p as *const *const *const std::ffi::c_void)).add($slot));
        f(p $(, $a)*)
    }};
}

/// A COM pointer; methods are called by their place in the vtable.
pub struct Com(pub H);
impl Drop for Com {
    fn drop(&mut self) { if !self.0.is_null() { unsafe { call!(self, 2, fn()) }; } }
}
pub(crate) use call;

#[repr(C)] #[derive(Clone, Copy, Default)] pub struct Point { pub x: i32, pub y: i32 }
#[repr(C)] #[derive(Clone, Copy, Default)] pub struct Rect { pub l: i32, pub t: i32, pub r: i32, pub b: i32 }
#[repr(C)] pub struct Msg { pub hwnd: H, pub message: u32, pub w: usize, pub l: isize, pub time: u32, pub pt: Point }
#[repr(C)] pub struct WndClass {
    pub style: u32, pub proc_: unsafe extern "system" fn(H, u32, usize, isize) -> isize, pub cls_extra: i32,
    pub wnd_extra: i32, pub inst: H, pub icon: H, pub cursor: H, pub brush: H, pub menu: *const u16, pub name: *const u16,
}
#[repr(C)] pub struct BitmapInfo {
    pub size: u32, pub w: i32, pub h: i32, pub planes: u16, pub bits: u16, pub compression: u32, pub image: u32,
    pub xppm: i32, pub yppm: i32, pub used: u32, pub important: u32, pub colors: u32,
}
#[repr(C)] pub struct MonitorInfo { pub size: u32, pub monitor: Rect, pub work: Rect, pub flags: u32 }
/// INPUT with its KEYBDINPUT member (40 bytes on x64).
#[repr(C)] #[derive(Clone, Copy)] pub struct KeyInput {
    pub ty: u32, pub pad: u32, pub vk: u16, pub scan: u16, pub flags: u32, pub time: u32, pub extra: usize, pub tail: [u32; 2],
}
const _: () = assert!(size_of::<KeyInput>() == 40);
#[repr(C)] pub struct WaveFormat {
    pub tag: u16, pub channels: u16, pub rate: u32, pub bytes_per_sec: u32, pub align: u16, pub bits: u16, pub extra: u16,
}
#[repr(C)] pub struct WaveHdr {
    pub data: *mut i16, pub len: u32, pub recorded: u32, pub user: usize, pub flags: u32, pub loops: u32,
    pub next: *mut c_void, pub reserved: usize,
}

#[repr(C)] pub struct PaintStruct { pub dc: H, pub erase: i32, pub rect: Rect, pub rest: [u32; 10] }
#[repr(C)] pub struct OpenFileName {
    pub size: u32, pub owner: H, pub inst: H, pub filter: *const u16, pub custom: *mut u16, pub max_custom: u32,
    pub index: u32, pub file: *mut u16, pub max_file: u32, pub title: *mut u16, pub max_title: u32, pub dir: *const u16,
    pub caption: *const u16, pub flags: u32, pub offset: u16, pub ext_offset: u16, pub ext: *const u16, pub data: isize,
    pub hook: H, pub template: *const u16, pub reserved: H, pub reserved2: u32, pub flags_ex: u32,
}
#[repr(C)] pub struct MenuInfo { pub size: u32, pub mask: u32, pub style: u32, pub max: u32, pub back: H, pub help: u32, pub data: usize }
#[repr(C)] pub struct MenuItem {
    pub size: u32, pub mask: u32, pub ty: u32, pub state: u32, pub id: u32, pub sub: H, pub on: H, pub off: H, pub data: usize,
    pub text: *const u16, pub len: u32, pub bitmap: H,
}
#[repr(C)] pub struct MeasureItem { pub ty: u32, pub ctl: u32, pub id: u32, pub w: u32, pub h: u32, pub data: usize }
#[repr(C)] pub struct DrawItem { pub ty: u32, pub ctl: u32, pub id: u32, pub action: u32, pub state: u32, pub item: H, pub dc: H, pub rect: Rect, pub data: usize }
const _: () = assert!(size_of::<MenuInfo>() == 40 && size_of::<MenuItem>() == 80 && size_of::<MeasureItem>() == 32 && size_of::<DrawItem>() == 64);
#[repr(C)] pub struct MouseTrack { pub size: u32, pub flags: u32, pub hwnd: H, pub time: u32 }
/// NMLINK: the header and the parts used here.
#[repr(C)] pub struct NotifyLink { pub from: H, pub id: usize, pub code: i32, pub mask: u32, pub index: i32, pub state: u32, pub state_mask: u32, pub item: [u16; 48], pub url: [u16; 2084] }
#[repr(C)] pub struct WaveInCaps { pub mid: u16, pub pid: u16, pub version: u32, pub name: [u16; 32], pub formats: u32, pub channels: u16, pub reserved: u16 }
#[repr(C)] pub struct NotifyIcon {
    pub size: u32, pub hwnd: H, pub id: u32, pub flags: u32, pub message: u32, pub icon: H, pub tip: [u16; 128], pub state: u32,
    pub mask: u32, pub info: [u16; 256], pub version: u32, pub info_title: [u16; 64], pub info_flags: u32, pub guid: [u32; 4], pub balloon: H,
}
const _: () = assert!(size_of::<OpenFileName>() == 152 && size_of::<PaintStruct>() == 72 && size_of::<WaveInCaps>() == 80 && size_of::<NotifyIcon>() == 976);

#[link(name = "user32")]
unsafe extern "system" {
    pub fn RegisterClassW(c: *const WndClass) -> u16;
    pub fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: H, menu: H, inst: H, p: H) -> H;
    pub fn DefWindowProcW(h: H, m: u32, w: usize, l: isize) -> isize;
    pub fn GetMessageW(m: *mut Msg, h: H, a: u32, b: u32) -> i32;
    pub fn DispatchMessageW(m: *const Msg) -> isize;
    pub fn PostMessageW(h: H, m: u32, w: usize, l: isize) -> i32;
    pub fn PostQuitMessage(code: i32);
    pub fn DestroyWindow(h: H) -> i32;
    pub fn ShowWindow(h: H, c: i32) -> i32;
    pub fn SetWindowPos(h: H, after: H, x: i32, y: i32, w: i32, hh: i32, f: u32) -> i32;
    pub fn GetWindowRect(h: H, r: *mut Rect) -> i32;
    pub fn UpdateLayeredWindow(h: H, dst: H, pos: *const Point, size: *const Point, src: H, sp: *const Point, key: u32, blend: *const u32, f: u32) -> i32;
    pub fn SetTimer(h: H, id: usize, ms: u32, f: H) -> usize;
    pub fn KillTimer(h: H, id: usize) -> i32;
    pub fn SetCapture(h: H) -> H;
    pub fn ReleaseCapture() -> i32;
    pub fn GetCursorPos(p: *mut Point) -> i32;
    pub fn LoadCursorW(i: H, n: *const u16) -> H;
    pub fn SendMessageW(h: H, m: u32, w: usize, l: isize) -> isize;
    pub fn FindWindowW(c: *const u16, n: *const u16) -> H;
    pub fn SetFocus(h: H) -> H;
    pub fn IsDialogMessageW(h: H, m: *const Msg) -> i32;
    pub fn TranslateMessage(m: *const Msg) -> i32;
    pub fn AdjustWindowRectExForDpi(r: *mut Rect, style: u32, menu: i32, ex: u32, dpi: u32) -> i32;
    pub fn LoadImageW(i: H, n: *const u16, ty: u32, w: i32, h: i32, f: u32) -> H;
    pub fn TrackMouseEvent(t: *mut MouseTrack) -> i32;
    pub fn SetCursor(c: H) -> H;
    pub fn ClientToScreen(h: H, p: *mut Point) -> i32;
    pub fn ScreenToClient(h: H, p: *mut Point) -> i32;
    pub fn SystemParametersInfoW(a: u32, n: u32, p: H, f: u32) -> i32;
    pub fn AllowSetForegroundWindow(pid: u32) -> i32;
    pub fn RegisterWindowMessageW(s: *const u16) -> u32;
    pub fn OpenClipboard(h: H) -> i32;
    pub fn EmptyClipboard() -> i32;
    pub fn SetClipboardData(f: u32, m: H) -> H;
    pub fn CloseClipboard() -> i32;
    pub fn LoadIconW(i: H, n: *const u16) -> H;
    pub fn RegisterHotKey(h: H, id: i32, mods: u32, vk: u32) -> i32;
    pub fn UnregisterHotKey(h: H, id: i32) -> i32;
    pub fn GetAsyncKeyState(vk: i32) -> i16;
    pub fn SendInput(n: u32, i: *const KeyInput, size: i32) -> u32;
    pub fn CreatePopupMenu() -> H;
    pub fn InsertMenuItemW(m: H, at: u32, by_place: i32, i: *const MenuItem) -> i32;
    pub fn SetMenuInfo(m: H, i: *const MenuInfo) -> i32;
    pub fn TrackPopupMenu(m: H, f: u32, x: i32, y: i32, r: i32, h: H, rc: H) -> i32;
    pub fn DestroyMenu(m: H) -> i32;
    pub fn GetForegroundWindow() -> H;
    pub fn SetForegroundWindow(h: H) -> i32;
    pub fn MessageBoxW(h: H, t: *const u16, c: *const u16, f: u32) -> i32;
    pub fn GetDpiForWindow(h: H) -> u32;
    pub fn SetProcessDpiAwarenessContext(c: isize) -> i32;
    pub fn MonitorFromRect(r: *const Rect, f: u32) -> H;
    pub fn SetLayeredWindowAttributes(h: H, key: u32, alpha: u8, f: u32) -> i32;
    pub fn SetWindowRgn(h: H, r: H, redraw: i32) -> i32;
    pub fn InvalidateRect(h: H, r: *const Rect, erase: i32) -> i32;
    pub fn BeginPaint(h: H, p: *mut PaintStruct) -> H;
    pub fn EndPaint(h: H, p: *const PaintStruct) -> i32;
    pub fn SetWindowTextW(h: H, s: *const u16) -> i32;
    pub fn GetKeyboardLayoutList(n: i32, l: *mut usize) -> i32;
    pub fn GetClientRect(h: H, r: *mut Rect) -> i32;
    pub fn FillRect(dc: H, r: *const Rect, b: H) -> i32;
    pub fn DrawTextW(dc: H, t: *const u16, n: i32, r: *mut Rect, f: u32) -> i32;
    pub fn GetMonitorInfoW(m: H, i: *mut MonitorInfo) -> i32;
}
#[link(name = "gdi32")]
unsafe extern "system" {
    pub fn CreateCompatibleDC(h: H) -> H;
    pub fn CreateDIBSection(dc: H, i: *const BitmapInfo, u: u32, bits: *mut *mut u32, s: H, o: u32) -> H;
    pub fn SelectObject(dc: H, o: H) -> H;
    pub fn DeleteObject(o: H) -> i32;
    pub fn CreateRoundRectRgn(l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> H;
    pub fn BitBlt(d: H, x: i32, y: i32, w: i32, h: i32, s: H, sx: i32, sy: i32, op: u32) -> i32;
    pub fn GdiFlush() -> i32;
    pub fn IntersectClipRect(dc: H, l: i32, t: i32, r: i32, b: i32) -> i32;
    pub fn SelectClipRgn(dc: H, r: H) -> i32;
    pub fn GetStockObject(i: i32) -> H;
    pub fn CreateSolidBrush(c: u32) -> H;
    pub fn CreateFontW(h: i32, w: i32, e: i32, o: i32, weight: i32, i: u32, u: u32, s: u32, cs: u32, op: u32, cp: u32, q: u32, pf: u32, face: *const u16) -> H;
    pub fn AddFontMemResourceEx(p: *const c_void, n: u32, r: H, count: *mut u32) -> H;
    pub fn GetLayout(dc: H) -> u32;
    pub fn OffsetRgn(r: H, x: i32, y: i32) -> i32;
    pub fn FillRgn(dc: H, r: H, b: H) -> i32;
    pub fn SetTextColor(dc: H, c: u32) -> u32;
    pub fn SetBkMode(dc: H, m: i32) -> i32;
    pub fn DeleteDC(dc: H) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn LoadLibraryExW(n: *const u16, f: H, fl: u32) -> H;
    pub fn GlobalAlloc(f: u32, n: usize) -> H;
    pub fn GlobalLock(m: H) -> H;
    pub fn GlobalUnlock(m: H) -> i32;
    pub fn GetModuleHandleW(n: *const u16) -> H;
    pub fn GetProcAddress(m: H, n: *const u8) -> *const c_void;
    pub fn CreateMutexW(a: H, own: i32, name: *const u16) -> H;
    pub fn GetUserDefaultUILanguage() -> u16;
    pub fn GetUserGeoID(class: i32) -> i32;
    pub fn GetLastError() -> u32;
    pub fn CreateEventW(a: H, manual: i32, init: i32, name: *const u16) -> H;
    pub fn WaitForSingleObject(h: H, ms: u32) -> u32;
    pub fn CloseHandle(h: H) -> i32;
}
#[link(name = "advapi32")]
unsafe extern "system" {
    pub fn RegSetKeyValueW(k: H, sub: *const u16, name: *const u16, ty: u32, data: *const c_void, len: u32) -> i32;
    pub fn RegDeleteTreeW(k: H, sub: *const u16) -> i32;
    pub fn RegDeleteKeyValueW(k: H, sub: *const u16, name: *const u16) -> i32;
    pub fn RegGetValueW(k: H, sub: *const u16, name: *const u16, f: u32, ty: *mut u32, data: H, len: *mut u32) -> i32;
}
#[link(name = "winmm")]
unsafe extern "system" {
    pub fn waveInGetNumDevs() -> u32;
    pub fn waveInGetDevCapsW(i: usize, c: *mut WaveInCaps, n: u32) -> u32;
    pub fn waveInOpen(h: *mut H, dev: u32, f: *const WaveFormat, cb: usize, inst: usize, fl: u32) -> u32;
    pub fn waveInPrepareHeader(h: H, hdr: *mut WaveHdr, n: u32) -> u32;
    pub fn waveInUnprepareHeader(h: H, hdr: *mut WaveHdr, n: u32) -> u32;
    pub fn waveInAddBuffer(h: H, hdr: *mut WaveHdr, n: u32) -> u32;
    pub fn waveInStart(h: H) -> u32;
    pub fn waveInStop(h: H) -> u32;
    pub fn waveInReset(h: H) -> u32;
    pub fn waveInClose(h: H) -> u32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    pub fn CoInitializeEx(p: H, f: u32) -> i32;
    pub fn CoCreateInstance(c: *const Guid, outer: H, ctx: u32, i: *const Guid, p: *mut H) -> i32;
}
#[link(name = "bcrypt")]
unsafe extern "system" { pub fn BCryptHash(alg: H, key: *const u8, kn: u32, b: *const u8, n: u32, out: *mut u8, on: u32) -> i32; }
#[link(name = "winhttp")]
unsafe extern "system" {
    pub fn WinHttpOpen(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, f: u32) -> H;
    pub fn WinHttpSetTimeouts(h: H, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
    pub fn WinHttpConnect(s: H, host: *const u16, port: u16, r: u32) -> H;
    pub fn WinHttpOpenRequest(c: H, verb: *const u16, path: *const u16, version: *const u16, referrer: *const u16, accept: *const *const u16, f: u32) -> H;
    pub fn WinHttpSendRequest(r: H, headers: *const u16, n: u32, body: *const c_void, bn: u32, total: u32, ctx: usize) -> i32;
    pub fn WinHttpReceiveResponse(r: H, x: H) -> i32;
    pub fn WinHttpQueryHeaders(r: H, what: u32, name: *const u16, b: H, n: *mut u32, i: *mut u32) -> i32;
    pub fn WinHttpReadData(r: H, b: *mut u8, n: u32, got: *mut u32) -> i32;
    pub fn WinHttpCloseHandle(h: H) -> i32;
}
#[link(name = "comctl32")]
unsafe extern "system" { pub fn InitCommonControlsEx(c: *const [u32; 2]) -> i32; }
#[link(name = "comdlg32")]
unsafe extern "system" { pub fn GetOpenFileNameW(o: *mut OpenFileName) -> i32; }
#[link(name = "shell32")]
unsafe extern "system" {
    pub fn ShellExecuteW(h: H, op: *const u16, file: *const u16, args: *const u16, dir: *const u16, show: i32) -> H;
    pub fn SHGetFolderPathW(h: H, id: i32, t: H, f: u32, p: *mut u16) -> i32;
    pub fn Shell_NotifyIconW(m: u32, d: *const NotifyIcon) -> i32;
    pub fn DragQueryFileW(d: H, i: u32, s: *mut u16, n: u32) -> u32;
    pub fn DragFinish(d: H);
}

pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
