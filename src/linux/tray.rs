//! The icon beside the clock, where the desktop has a place for one.
use super::ffi::*;
use super::{app, c, c_path, menu};
use std::ffi::c_int;
use std::path::Path;

pub enum Tray { Indicator(H, unsafe extern "C" fn(H, H)), Icon(H) }

impl Tray {
    pub fn new(icon: &Path) -> Tray {
        indicator(icon).unwrap_or_else(|| unsafe {
            let i = gtk_status_icon_new_from_file(c_path(icon).as_ptr());
            on_event(i, "button-release-event", |e| {
                let mut b = 0;
                gdk_event_get_button(e, &mut b);
                match b { 1 => { app::hide_or_show(); app::refresh() } 3 => app::menu(), _ => {} }
                true
            });
            Tray::Icon(i)
        })
    }

    pub fn tip(&self, s: &str) { if let Tray::Icon(i) = self { unsafe { gtk_status_icon_set_tooltip_text(*i, c(s).as_ptr()) } } }

    /// An indicator has only a menu, made before it is opened.
    pub fn update(&self, make: impl FnOnce() -> H) {
        if let Tray::Indicator(i, set_menu) = self { let m = make(); unsafe { gtk_widget_show_all(m); set_menu(*i, m) } }
    }
}

fn indicator(icon: &Path) -> Option<Tray> {
    let l = library(&["libayatana-appindicator3.so.1", "libappindicator3.so.1"])?;
    let new = func!(l, "app_indicator_new", fn(Str, Str, c_int) -> H)?;
    let status = func!(l, "app_indicator_set_status", fn(H, c_int))?;
    let title = func!(l, "app_indicator_set_title", fn(H, Str))?;
    let set_menu = func!(l, "app_indicator_set_menu", fn(H, H))?;
    unsafe {
        let i = new(c"avatype".as_ptr(), c_path(icon).as_ptr(), 0);
        if i.is_null() { return None }
        title(i, c"AvaType".as_ptr());
        let m = menu::new(); // it is not shown without one
        set_menu(i, m);
        status(i, 1);
        Some(Tray::Indicator(i, set_menu))
    }
}
