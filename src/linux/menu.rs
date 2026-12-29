//! Pop-up menus. An item runs the command it is made with, on the state that was shown.
use super::ffi::*;
use super::{app, c};
use std::cell::{Cell, RefCell};
use std::ptr::null_mut;
use std::rc::Rc;

type Shown = Rc<(Vec<String>, Vec<String>)>;
thread_local! {
    static SHOWN: RefCell<Shown> = RefCell::new(Rc::new((Vec::new(), Vec::new())));
    static LAST: Cell<H> = const { Cell::new(null_mut()) };
}

/// The texts and microphones the next menu will offer.
pub fn shows(history: &[String], mics: &[String]) { SHOWN.set(Rc::new((history.to_vec(), mics.to_vec()))) }

pub fn new() -> H { unsafe { gtk_menu_new() } }
pub fn add(m: H, id: usize, text: &str, check: bool, enabled: bool) {
    unsafe {
        let i = if check { gtk_check_menu_item_new_with_label(c(text).as_ptr()) } else { gtk_menu_item_new_with_label(c(text).as_ptr()) };
        if check { gtk_check_menu_item_set_active(i, 1) }
        gtk_widget_set_sensitive(i, enabled as i32);
        let shown = SHOWN.with_borrow(Rc::clone);
        // after the menu has closed and let go of the mouse
        on(i, "activate", move || { let shown = shown.clone(); every(1, move || { app::command(id, &shown.0, &shown.1); false }) });
        gtk_menu_shell_append(m, i);
    }
}
pub fn line(m: H) { unsafe { gtk_menu_shell_append(m, gtk_separator_menu_item_new()) } }
pub fn sub(m: H, s: H, text: &str) {
    unsafe {
        let i = gtk_menu_item_new_with_label(c(text).as_ptr());
        gtk_menu_item_set_submenu(i, s);
        gtk_menu_shell_append(m, i);
    }
}

/// Shows the menu at the mouse, or under a widget. The one before is gone then.
pub fn popup(m: H, under: Option<H>) {
    unsafe {
        gtk_widget_show_all(m);
        let old = LAST.replace(m);
        if !old.is_null() { gtk_widget_destroy(old) }
        match under { None => gtk_menu_popup_at_pointer(m, null_mut()), Some(w) => gtk_menu_popup_at_widget(m, w, 7, 1, null_mut()) }
    }
}
/// Whether one is on the screen now.
pub fn open() -> bool { let m = LAST.get(); !m.is_null() && unsafe { gtk_widget_get_visible(m) } != 0 }
