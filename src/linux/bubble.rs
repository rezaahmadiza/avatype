//! The small text panel over the button. Clicks go through it; it never takes the focus.
use super::ffi::*;
use std::ptr::null_mut;

pub struct Bubble { win: H, label: H, shown: String }

/// A window without a frame that stays above others, never has the focus and may be partly transparent.
pub fn floating() -> H {
    unsafe {
        let w = gtk_window_new(1); // not managed: placed where we say
        gtk_window_set_type_hint(w, 4); // utility
        gtk_window_set_accept_focus(w, 0);
        let v = gdk_screen_get_rgba_visual(gtk_widget_get_screen(w));
        if !v.is_null() { gtk_widget_set_visual(w, v) }
        gtk_widget_set_app_paintable(w, 1);
        w
    }
}

impl Bubble {
    pub fn new() -> Bubble {
        unsafe {
            let (win, label) = (floating(), gtk_label_new(c"".as_ptr()));
            class(win, &["bubble"]);
            class(label, &["bubble-text"]);
            gtk_label_set_line_wrap(label, 1);
            gtk_label_set_line_wrap_mode(label, 2);
            gtk_label_set_max_width_chars(label, 52);
            gtk_container_add(win, label);
            gtk_widget_show(label);
            let none = cairo_region_create();
            gtk_widget_input_shape_combine_region(win, none);
            cairo_region_destroy(none);
            Bubble { win, label, shown: String::new() }
        }
    }

    /// `at`: the button's place, `area`: its screen.
    pub fn show(&mut self, at: Rect, area: Rect, s: &str) {
        if s == self.shown { return }
        if s.is_empty() { return self.hide() }
        self.shown = s.into();
        unsafe {
            gtk_label_set_text(self.label, super::c(s).as_ptr());
            // a label that may wrap asks for the height of its narrowest form: hold it at the width it likes
            let mut n = [0; 2];
            gtk_widget_set_size_request(self.label, -1, -1);
            gtk_widget_get_preferred_size(self.label, null_mut(), &mut n);
            gtk_widget_set_size_request(self.label, n[0], -1);
            gtk_widget_get_preferred_size(self.win, null_mut(), &mut n);
            gtk_window_resize(self.win, n[0], n[1]);
            let x = (at.x + (at.w - n[0]) / 2).min(area.x + area.w - n[0] - 4).max(area.x + 4);
            let y = if at.y - n[1] - 4 >= area.y { at.y - n[1] - 4 } else { at.y + at.h + 4 };
            gtk_window_move(self.win, x, y);
            gtk_widget_show(self.win);
            gdk_window_raise(gtk_widget_get_window(self.win));
        }
    }

    pub fn hide(&mut self) {
        self.shown.clear();
        unsafe { gtk_widget_hide(self.win) };
    }
}
