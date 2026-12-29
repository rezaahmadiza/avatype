//! A plain window of texts and buttons: "about", questions and errors.
use super::ffi::*;
use super::{c, take};
use std::cell::Cell;
use std::ptr::null_mut;
use std::rc::Rc;

pub enum Item<'a> {
    /// The program's icon with a large title
    Title(&'a str),
    Text(&'a str),
    /// Text, and an address that opens in the browser
    Link(&'a str, &'a str),
    /// Who made it, with a heart
    Credit,
}
thread_local!(static OPEN: Cell<H> = const { Cell::new(null_mut()) });

fn escape(s: &str) -> String { String::from_utf8(unsafe { take(g_markup_escape_text(c(s).as_ptr(), -1)) }.unwrap_or_default()).unwrap_or_default() }

/// A text of several lines.
pub fn label(markup: &str) -> H {
    unsafe {
        let l = gtk_label_new(null_mut::<i8>().cast());
        gtk_label_set_markup(l, c(markup).as_ptr());
        gtk_label_set_line_wrap(l, 1);
        gtk_label_set_line_wrap_mode(l, 2); // long paths may break inside
        gtk_label_set_max_width_chars(l, 62);
        gtk_label_set_xalign(l, 0.0);
        gtk_widget_set_halign(l, 1);
        l
    }
}
pub fn credit() -> H {
    let [before, after] = crate::about::credit();
    label(&format!("{before} <span foreground=\"#E5283F\">\u{2764}\u{FE0E}</span> {after}"))
}

/// Whether a window is open.
pub fn busy() -> bool { !OPEN.get().is_null() }

/// Shows the window until a button is pressed: its number from 1 (0: closed). The second is for Windows. If one is open
/// already, brings that to the front.
pub fn show(caption: &str, items: &[Item], buttons: &[&str]) -> (usize, Vec<bool>) {
    unsafe {
        if !OPEN.get().is_null() {
            gtk_window_present(OPEN.get());
            return (0, Vec::new());
        }
        let win = gtk_window_new(0);
        OPEN.set(win);
        class(win, &["panel"]);
        gtk_window_set_title(win, c(caption).as_ptr());
        gtk_window_set_resizable(win, 0);
        gtk_window_set_position(win, 1);
        gtk_window_set_keep_above(win, 1);
        let all = gtk_box_new(1, 12);
        class(all, &["panel-body"]);
        gtk_container_add(win, all);
        for i in items {
            let w = match i {
                Item::Title(s) => {
                    let b = gtk_box_new(0, 14);
                    let p = picture(crate::draw::Look::Idle, 60, gtk_widget_get_scale_factor(win), 0.0, 0.0);
                    gtk_box_pack_start(b, gtk_image_new_from_surface(p), 0, 0, 0);
                    cairo_surface_destroy(p);
                    let l = label(&escape(s));
                    class(l, &["title"]);
                    gtk_box_pack_start(b, l, 1, 1, 0);
                    b
                }
                Item::Text(s) => label(&escape(s)),
                Item::Link(s, url) => label(&format!("{} <a href=\"{}\">{}</a>", escape(s), escape(url), escape(url.trim_start_matches("https://")))),
                Item::Credit => credit(),
            };
            gtk_box_pack_start(all, w, 0, 0, 0);
        }
        let (answer, wait) = (Rc::new(Cell::new(0)), g_main_loop_new(null_mut(), 0));
        let row = gtk_box_new(0, 10);
        gtk_widget_set_halign(row, 2);
        let mut main = null_mut();
        for (i, s) in buttons.iter().enumerate() {
            let b = gtk_button_new_with_label(c(s).as_ptr());
            class(b, if i == 0 { &["btn", "main"] } else { &["btn"] });
            let answer = answer.clone();
            on(b, "clicked", move || { answer.set(i + 1); g_main_loop_quit(wait) });
            gtk_box_pack_start(row, b, 0, 0, 0);
            if i == 0 { main = b }
        }
        gtk_box_pack_start(all, row, 0, 0, 6);
        on_event(win, "delete-event", move |_| { g_main_loop_quit(wait); true });
        on_event(win, "key-press-event", move |e| {
            let mut k = 0;
            gdk_event_get_keyval(e, &mut k);
            if k == 0xFF1B { g_main_loop_quit(wait) } // Esc
            k == 0xFF1B
        });
        gtk_widget_show_all(win);
        if !main.is_null() { gtk_widget_grab_focus(main) }
        gtk_window_present(win);
        g_main_loop_run(wait);
        gtk_widget_destroy(win);
        g_main_loop_unref(wait);
        OPEN.set(null_mut());
        (answer.get(), Vec::new())
    }
}
