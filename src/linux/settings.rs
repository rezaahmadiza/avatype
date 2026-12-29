//! The settings window: the same pages and rows as on Windows, made of GTK widgets.
use super::ffi::*;
use super::{app, c, menu, panel, portal};
use crate::draw::Look;
use crate::lang::t;
use crate::shared::{Act, HOTKEYS, Row, State, default_mic, pages, rows};
use std::cell::{Cell, RefCell};
use std::ptr::null_mut;

const FILES: usize = 2;

struct Ui {
    win: H,
    /// Where the rows are, and the rows with their widgets: the row itself, and the part that changes.
    list: H,
    rows: Vec<(Row, H, H)>,
    page: usize,
    file: bool,
    idle: bool,
    busy: bool,
}
thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
    /// A switch is being set by us, not by the user.
    static QUIET: Cell<bool> = const { Cell::new(false) };
}

/// The colors of the windows: as in the Windows version.
pub fn style() {
    let dark = portal::dark().unwrap_or_else(|| unsafe {
        let (mut on, mut name) = (0i32, null_mut());
        let s = gtk_settings_get_default();
        g_object_get(s, c"gtk-application-prefer-dark-theme".as_ptr(), &raw mut on, c"gtk-theme-name".as_ptr(), &raw mut name, null_mut::<u8>());
        on != 0 || super::take(name).is_some_and(|n| String::from_utf8_lossy(&n).to_lowercase().contains("dark"))
    });
    let [back, card, line, text, dim, accent, tint, on_accent, side0, side1, hero0, hero1] = if dark {
        ["#12161D", "#1D232E", "#2D3646", "#EDF1F8", "#9CA8BB", "#6BA0FF", "#24324C", "#0D1524", "#1E2C47", "#0E1420", "#1B3F86", "#2B66C9"]
    } else {
        ["#F4F6FB", "#FFFFFF", "#E1E6EF", "#1A2333", "#5D6980", "#1F63CC", "#E6EEFB", "#FFFFFF", "#243A63", "#131F38", "#1A56BE", "#4A8DF0"]
    };
    let css = format!("
window.settings, window.panel, .bubble-text, menu {{ font-family: Vazirmatn, sans-serif; font-size: 13.5px; }}
window.bubble {{ background: transparent; }}
.bubble-text {{ background: #213354; color: #fff; border-radius: 9px; padding: 8px 12px; font-size: 15px; }}
window.settings, window.panel {{ background: {back}; color: {text}; }}
window.settings label, window.panel label {{ color: {text}; }}
window.panel {{ background: {card}; }}
.panel-body {{ padding: 24px; }}
.panel-body label {{ font-size: 14px; }}
.panel-body label.title {{ font-size: 21px; font-weight: 600; }}
.panel-body label link {{ color: {accent}; }}
.side {{ background: linear-gradient(to bottom, {side0}, {side1}); padding: 20px 12px 16px 12px; }}
.side label {{ color: #C9D3E6; }}
.side .name {{ color: #fff; font-weight: 600; font-size: 15px; }}
.side .sub {{ color: #B4C1DA; font-size: 12px; }}
.side button {{ background: transparent; border: none; box-shadow: none; text-shadow: none; border-radius: 9px; padding: 10px 12px; }}
.side button image {{ color: #C9D3E6; -gtk-icon-shadow: none; }}
.side button:hover {{ background: rgba(255,255,255,0.09); }}
.side button.on {{ background: rgba(255,255,255,0.18); }}
.side button.on label {{ color: #fff; font-weight: 600; }}
.side button.on image {{ color: #fff; }}
.page {{ padding: 20px 24px; }}
.page .page-title {{ font-size: 21px; font-weight: 600; }}
.card {{ background: {card}; border: 1px solid {line}; border-radius: 11px; padding: 13px 15px; }}
.card .icon {{ background: {tint}; border-radius: 10px; min-width: 38px; min-height: 38px; }}
.card .icon image {{ color: {accent}; }}
.card .strong, .section {{ font-weight: 600; font-size: 14px; }}
.card .small, .note {{ color: {dim}; font-size: 12px; }}
.off {{ opacity: 0.55; }}
.hero {{ background: linear-gradient(to right, {hero0}, {hero1}); border-radius: 14px; padding: 14px 18px; }}
.hero label {{ color: #fff; }}
.hero .big {{ font-size: 21px; font-weight: 600; }}
.btn, .recent {{ background: {back}; color: {text}; border: 1px solid {line}; border-radius: 8px; padding: 6px 16px; box-shadow: none; text-shadow: none; }}
.btn label {{ color: {text}; font-size: 13.5px; }}
.btn:hover, .recent:hover {{ background: {tint}; border-color: {accent}; }}
.btn.main {{ background: {accent}; border-color: {accent}; }}
.btn.main label {{ color: {on_accent}; }}
.btn.main:hover {{ background: shade({accent}, 0.9); }}
.pick {{ background: {back}; border: 1px solid {line}; border-radius: 10px; padding: 2px; }}
.pick button {{ background: transparent; border: none; box-shadow: none; text-shadow: none; border-radius: 8px; padding: 4px 14px; min-width: 52px; }}
.pick button label {{ color: {dim}; }}
.pick button:hover label {{ color: {accent}; }}
.pick button.on {{ background: {accent}; }}
.pick button.on label {{ color: {on_accent}; font-weight: 600; }}
.card switch {{ background: {dim}; border: none; border-radius: 12px; box-shadow: none; outline-offset: 2px; min-width: 44px; font-size: 0; }}
.card switch:checked {{ background: {accent}; }}
.card switch slider {{ background: #fff; border: 3px solid transparent; background-clip: padding-box; border-radius: 12px; min-width: 24px; min-height: 24px; box-shadow: none; margin: 0; }}
.card switch image {{ color: transparent; }}
.drop {{ background: {tint}; border: 2px dashed {accent}; border-radius: 14px; padding: 26px; box-shadow: none; text-shadow: none; }}
.drop .big {{ font-size: 19px; font-weight: 600; }}
.drop image {{ color: {accent}; }}
.recent {{ background: {card}; border-radius: 11px; padding: 13px 15px; }}
progressbar trough, progressbar progress {{ min-height: 10px; border-radius: 5px; border: none; }}
progressbar trough {{ background: {line}; }}
progressbar progress {{ background: {accent}; }}
");
    thread_local!(static CSS: Cell<H> = const { Cell::new(null_mut()) });
    unsafe {
        if CSS.get().is_null() {
            CSS.set(gtk_css_provider_new());
            gtk_style_context_add_provider_for_screen(gdk_screen_get_default(), CSS.get(), 650); // above the theme
        }
        let mut e = null_mut();
        if gtk_css_provider_load_from_data(CSS.get(), c(&css).as_ptr(), -1, &mut e) == 0 && !e.is_null() {
            eprintln!("style: {}", std::ffi::CStr::from_ptr((*e).message).to_string_lossy());
            g_error_free(e);
        }
    }
}

/// The Windows icon letters, as icons of the desktop. The first that the theme has.
fn image(icon: char, size: i32) -> Option<H> {
    let names: &[&str] = match icon {
        '\u{E713}' => &["preferences-system-symbolic", "emblem-system-symbolic"],
        '\u{E720}' => &["audio-input-microphone-symbolic"],
        '\u{E8D6}' => &["audio-x-generic-symbolic", "folder-music-symbolic"],
        '\u{E81C}' => &["document-open-recent-symbolic"],
        '\u{E946}' => &["help-about-symbolic", "dialog-information-symbolic"],
        '\u{E774}' => &["preferences-desktop-locale-symbolic", "applications-internet-symbolic"],
        '\u{E765}' => &["input-keyboard-symbolic"],
        '\u{F2B7}' => &["accessories-character-map-symbolic", "preferences-desktop-locale-symbolic"],
        '\u{E7B3}' => &["view-reveal-symbolic", "view-visible-symbolic", "view-fullscreen-symbolic"],
        '\u{E7E8}' => &["system-shutdown-symbolic"],
        '\u{E945}' => &["media-playback-start-symbolic"],
        '\u{E8BD}' => &["user-available-symbolic", "audio-volume-high-symbolic"],
        '\u{E8D2}' => &["tools-check-spelling-symbolic", "format-text-bold-symbolic"],
        '\u{E82D}' => &["accessories-dictionary-symbolic", "x-office-address-book-symbolic", "text-x-generic-symbolic"],
        '\u{E7F0}' => &["media-view-subtitles-symbolic", "video-x-generic-symbolic"],
        '\u{E896}' => &["folder-download-symbolic", "software-update-available-symbolic", "go-down-symbolic"],
        '\u{E895}' => &["view-refresh-symbolic"],
        '\u{E823}' => &["document-open-recent-symbolic", "alarm-symbolic"],
        '\u{E943}' => &["applications-engineering-symbolic", "utilities-terminal-symbolic"],
        '\u{E8F1}' => &["system-search-symbolic", "folder-symbolic"],
        '\u{E898}' => &["document-send-symbolic", "folder-open-symbolic", "document-open-symbolic"],
        '\u{E711}' => &["window-close-symbolic"],
        _ => &[],
    };
    unsafe {
        let theme = gtk_icon_theme_get_default();
        let name = names.iter().map(|n| c(n)).find(|n| gtk_icon_theme_has_icon(theme, n.as_ptr()) != 0)?;
        let i = gtk_image_new_from_icon_name(name.as_ptr(), 1);
        gtk_image_set_pixel_size(i, size);
        Some(i)
    }
}

/// One line of text, cut with "..." if it has no room.
fn text(s: &str, classes: &[&str]) -> H {
    unsafe {
        let l = gtk_label_new(c(s).as_ptr());
        class(l, classes);
        gtk_label_set_ellipsize(l, 3);
        gtk_label_set_xalign(l, 0.0);
        l
    }
}
fn hbox(gap: i32, classes: &[&str]) -> H { let b = unsafe { gtk_box_new(0, gap) }; class(b, classes); b }
fn vbox(gap: i32, classes: &[&str]) -> H { let b = unsafe { gtk_box_new(1, gap) }; class(b, classes); b }
fn add(b: H, w: H, grow: bool) { unsafe { gtk_box_pack_start(b, w, grow as i32, grow as i32, 0) } }
fn name(w: H, act: Act) { unsafe { gtk_widget_set_name(w, c(&format!("{act:?}").replace(|c: char| !c.is_ascii_alphanumeric(), "-")).as_ptr()) } }

fn do_it(act: Act, w: H) {
    let Some(s) = app::state() else { return };
    match act {
        Act::Page(p) => { ui(|u| u.page = p); build() }
        Act::Cmd(0) => {}
        Act::Cmd(n) => { app::command(n, &s.history, &[]); }
        Act::Url(u) => app::open(u.as_ref()),
        Act::Mics => {
            let mics = crate::audio::microphones();
            menu::shows(&[], &mics);
            let m = menu::new();
            menu::add(m, 200, default_mic(), !mics.contains(&s.config.mic), s.idle);
            for (i, n) in mics.iter().enumerate() { menu::add(m, 201 + i, n, *n == s.config.mic, s.idle) }
            menu::popup(m, Some(w));
        }
        Act::Keys => {
            menu::shows(&[], &[]);
            let m = menu::new();
            for (i, k) in HOTKEYS.iter().enumerate() { menu::add(m, 10 + i, k, i == s.config.hotkey, true) }
            menu::popup(m, Some(w));
        }
    }
}
/// Out of the signal: what is done may replace the widget that sent it.
fn press(b: H, act: Act) {
    name(b, act);
    on(b, "clicked", move || every(1, move || { do_it(act, b); false }));
}

/// The widget of a row, and the part of it that changes.
fn row(r: &Row) -> (H, H) {
    let labels = |icon: char, title: &str, sub: &str, enabled: bool| {
        let b = hbox(14, &["card"]);
        if !enabled { class(b, &["off"]) }
        if let Some(i) = image(icon, 18) {
            let p = hbox(0, &["icon"]);
            unsafe { gtk_widget_set_valign(p, 3) };
            add(p, i, true);
            add(b, p, false);
        }
        let v = vbox(3, &[]);
        unsafe { gtk_widget_set_valign(v, 3) };
        add(v, text(title, &["strong"]), false);
        add(v, text(sub, &["small"]), false);
        add(b, v, true);
        b
    };
    let end = |b: H, w: H| unsafe {
        gtk_widget_set_valign(w, 3);
        gtk_box_pack_end(b, w, 0, 0, 0);
    };
    unsafe {
        match r {
            Row::Hero(title, sub) => {
                let b = hbox(16, &["hero"]);
                let p = picture(Look::Idle, 72, app::scale(), 0.0, 0.0);
                add(b, gtk_image_new_from_surface(p), false);
                cairo_surface_destroy(p);
                let v = vbox(6, &[]);
                gtk_widget_set_valign(v, 3);
                add(v, text(title, &["big"]), false);
                add(v, text(sub, &[]), false);
                add(b, v, true);
                (b, b)
            }
            Row::Section(s) => { let l = text(s, &["section"]); (l, l) }
            Row::Toggle(icon, title, sub, value, cmd, enabled) => {
                let (b, s, act) = (labels(*icon, title, sub, *enabled), gtk_switch_new(), Act::Cmd(*cmd));
                gtk_switch_set_active(s, *value as i32);
                gtk_widget_set_sensitive(s, *enabled as i32);
                name(s, act);
                on_event(s, "notify::active", move |_| { if !QUIET.get() { every(1, move || { do_it(act, s); false }) } false });
                end(b, s);
                (b, s)
            }
            Row::Pick(icon, title, sub, options, enabled) => {
                let (b, p) = (labels(*icon, title, sub, *enabled), hbox(0, &["pick"]));
                for (label, chosen, cmd) in options {
                    let o = gtk_button_new_with_label(c(label).as_ptr());
                    if *chosen { class(o, &["on"]) }
                    gtk_widget_set_sensitive(o, *enabled as i32);
                    press(o, Act::Cmd(*cmd));
                    add(p, o, false);
                }
                end(b, p);
                (b, p)
            }
            Row::Button(icon, title, sub, label, act, main, enabled) => {
                let (b, k, l) = (labels(*icon, title, sub, *enabled), gtk_button_new(), text(label, &[]));
                class(k, if *main { &["btn", "main"] } else { &["btn"] });
                gtk_label_set_max_width_chars(l, 28);
                gtk_label_set_xalign(l, 0.5);
                gtk_container_add(k, l);
                gtk_widget_set_sensitive(k, *enabled as i32);
                press(k, *act);
                end(b, k);
                (b, k)
            }
            Row::Drop(enabled) => {
                let (b, v) = (gtk_button_new(), vbox(10, &[]));
                class(b, &["drop"]);
                if let Some(i) = image('\u{E898}', 48) { add(v, i, false) }
                for (s, k) in [(if *enabled { t!("فایل‌ها را اینجا رها کنید", "Drop files here") } else { t!("بعد از پایان ضبط", "After the recording") }, "big"),
                    (t!("یا برای انتخاب کلیک کنید: صدا، ویدیو، ویس تلگرام و واتساپ", "Or click to choose: audio, video, Telegram and WhatsApp voice messages"), "note")] {
                    let l = text(s, &[k]);
                    gtk_label_set_xalign(l, 0.5);
                    add(v, l, false);
                }
                gtk_container_add(b, v);
                gtk_widget_set_sensitive(b, *enabled as i32);
                press(b, Act::Cmd(6));
                (b, b)
            }
            Row::Progress(title, done) => {
                let (b, bar, stop) = (vbox(16, &["card"]), gtk_progress_bar_new(), gtk_button_new_with_label(c(t!("لغو", "Cancel")).as_ptr()));
                gtk_progress_bar_set_fraction(bar, *done as f64);
                let l = text(title, &["strong"]);
                gtk_label_set_xalign(l, 0.5);
                class(stop, &["btn"]);
                gtk_widget_set_halign(stop, 3);
                press(stop, Act::Cmd(7));
                for w in [l, bar, stop] { add(b, w, false) }
                (b, bar)
            }
            Row::Recent(i, s) => {
                let b = gtk_button_new();
                class(b, &["recent"]);
                gtk_container_add(b, text(s, &[]));
                press(b, Act::Cmd(100 + i));
                (b, b)
            }
            Row::Empty(s) | Row::Text(s) => {
                let l = panel::label("");
                gtk_label_set_text(l, c(s).as_ptr());
                class(l, &["note"]);
                (l, l)
            }
            Row::Credit => { let l = panel::credit(); gtk_widget_set_halign(l, 3); (l, l) }
        }
    }
}

fn ui<R>(f: impl FnOnce(&mut Ui) -> R) -> Option<R> { UI.with(|u| u.try_borrow_mut().ok().and_then(|mut u| u.as_mut().map(f))) }

/// Something the window shows has changed: makes only the rows anew that did.
pub fn refresh() {
    let Some(state) = ui(|_| ()).and_then(|_| app::state()) else { return };
    ui(|u| {
        // a file has begun by itself: show how it goes
        if state.file && !u.file && u.page != FILES { u.file = true; u.busy = true; return }
        (u.file, u.idle) = (state.file, state.idle);
        update(u, &state);
    });
    if ui(|u| std::mem::take(&mut u.busy)) == Some(true) { ui(|u| u.page = FILES); build() }
}
fn update(u: &mut Ui, state: &State) {
    unsafe {
        let focus = gtk_window_get_focus(u.win);
        let focus = if focus.is_null() { None } else { Some(std::ffi::CStr::from_ptr(gtk_widget_get_name(focus)).to_owned()) };
        let new = rows(state, u.page);
        while u.rows.len() > new.len() { if let Some((_, w, _)) = u.rows.pop() { gtk_widget_destroy(w) } }
        for (i, r) in new.into_iter().enumerate() {
            match u.rows.get_mut(i) {
                Some((old, ..)) if *old == r => continue,
                Some((old @ Row::Toggle(..), _, s)) if matches!((&*old, &r), (Row::Toggle(_, a, b, _, c, d), Row::Toggle(_, e, f, _, g, h)) if (a, b, c, d) == (e, f, g, h)) => {
                    let Row::Toggle(_, _, _, value, ..) = r else { continue };
                    QUIET.set(true);
                    if (gtk_switch_get_active(*s) != 0) != value { gtk_switch_set_active(*s, value as i32) }
                    QUIET.set(false);
                    *old = r;
                    continue;
                }
                Some((old, w, bar)) if matches!((&*old, &r), (Row::Progress(..), Row::Progress(..))) => {
                    if let Row::Progress(title, done) = &r {
                        gtk_progress_bar_set_fraction(*bar, *done as f64);
                        if !matches!(old, Row::Progress(t, _) if t == title) { let l = first(*w); if !l.is_null() { gtk_label_set_text(l, c(title).as_ptr()) } }
                    }
                    *old = r;
                    continue;
                }
                _ => {}
            }
            let (w, part) = row(&r);
            gtk_box_pack_start(u.list, w, 0, 0, 0);
            gtk_box_reorder_child(u.list, w, i as i32);
            gtk_widget_show_all(w);
            if i < u.rows.len() {
                let old = std::mem::replace(&mut u.rows[i], (r, w, part));
                gtk_widget_destroy(old.1);
            } else { u.rows.push((r, w, part)) }
            // the keyboard stays where it was
            if let Some(f) = &focus && let Some(x) = named(w, f) { gtk_widget_grab_focus(x) }
        }
    }
}
fn children(w: H) -> Vec<H> {
    unsafe {
        let l = gtk_container_get_children(w);
        let (mut v, mut p) = (Vec::new(), l);
        while !p.is_null() { v.push((*p).data); p = (*p).next }
        g_list_free(l);
        v
    }
}
fn first(w: H) -> H { children(w).first().copied().unwrap_or(null_mut()) }
/// A widget with this name in the boxes of a row.
fn named(w: H, name: &std::ffi::CStr) -> Option<H> {
    if unsafe { std::ffi::CStr::from_ptr(gtk_widget_get_name(w)) } == name { return Some(w) }
    if unsafe { g_type_check_instance_is_a(w, gtk_box_get_type()) } == 0 { return None }
    children(w).into_iter().find_map(|c| named(c, name))
}

/// Fills the window: at its start, for another page or another language.
fn build() {
    let Some(state) = app::state() else { return };
    ui(|u| unsafe {
        style();
        for w in children(u.win) { gtk_widget_destroy(w) }
        u.rows.clear();
        (u.file, u.idle) = (state.file, state.idle);
        gtk_window_set_title(u.win, c(t!("آواتایپ - تنظیمات", "AvaType - Settings")).as_ptr());
        let all = hbox(0, &[]);

        let side = vbox(4, &["side"]);
        gtk_widget_set_size_request(side, 224, -1);
        let head = hbox(10, &[]);
        let p = picture(Look::Idle, 48, app::scale(), 0.0, 0.0);
        add(head, gtk_image_new_from_surface(p), false);
        cairo_surface_destroy(p);
        let names = vbox(0, &[]);
        gtk_widget_set_valign(names, 3);
        add(names, text(t!("آواتایپ", "AvaType"), &["name"]), false);
        add(names, text(t!("گفتار به متن", "Speech to text"), &["sub"]), false);
        add(head, names, true);
        gtk_box_pack_start(side, head, 0, 0, 8);
        let item = |icon: char, label: &str, act: Act, chosen: bool| {
            let (b, h) = (gtk_button_new(), hbox(12, &[]));
            if let Some(i) = image(icon, 16) { add(h, i, false) }
            add(h, text(label, &[]), true);
            gtk_container_add(b, h);
            if chosen { class(b, &["on"]) }
            press(b, act);
            b
        };
        for (i, (icon, label)) in pages().iter().enumerate() { add(side, item(*icon, label, Act::Page(i), i == u.page), false) }
        gtk_box_pack_end(side, item('\u{E711}', t!("خروج از برنامه", "Exit"), Act::Cmd(4), false), 0, 0, 0);
        add(all, side, false);

        let page = vbox(14, &["page"]);
        add(page, text(pages()[u.page].1, &["page-title"]), false);
        u.list = vbox(8, &[]);
        add(page, u.list, false);
        let s = gtk_scrolled_window_new(null_mut(), null_mut());
        gtk_scrolled_window_set_policy(s, 2, 1);
        gtk_container_add(s, page);
        add(all, s, true);
        gtk_container_add(u.win, all);
        update(u, &state);
        gtk_widget_show_all(all);
    });
}

/// The language of the windows has changed.
pub fn rename() { if ui(|_| ()).is_some() { build() } }

pub fn show() {
    if let Some(w) = ui(|u| u.win) { return unsafe { gtk_window_present(w) } }
    unsafe {
        let win = gtk_window_new(0);
        class(win, &["settings"]);
        gtk_window_set_default_size(win, 900, 640);
        gtk_window_set_position(win, 1);
        on(win, "destroy", || { UI.take(); });
        on_event(win, "key-press-event", move |e| {
            let mut k = 0;
            gdk_event_get_keyval(e, &mut k);
            if k == 0xFF1B { every(1, move || { if ui(|u| u.win == win) == Some(true) { gtk_widget_destroy(win) } false }) }
            k == 0xFF1B
        });
        takes_files(win);
        UI.set(Some(Ui { win, list: null_mut(), rows: Vec::new(), page: 0, file: false, idle: true, busy: false }));
        build();
        gtk_widget_show(win);
        gtk_window_present(win);
    }
}
/// Opens a page, for pictures of the window.
pub fn page(p: usize) { show(); ui(|u| u.page = p.min(4)); build() }
