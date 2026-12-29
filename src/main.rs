#![cfg_attr(windows, windows_subsystem = "windows")]
//! AvaType: a floating microphone button that types what you say into the focused text field.
//!
//! The recognizer, the text rules and what the menu and settings say are shared. The windows, the microphone, typing and
//! installing are written for each system: for Linux in `src/linux`.
mod about;
mod asr;
mod audio;
mod config;
mod draw;
mod lang;
mod live;
mod shared;
mod text;
mod update;

#[cfg(windows)] mod app;
#[cfg(windows)] mod bubble;
#[cfg(windows)] mod font;
#[cfg(windows)] mod media;
#[cfg(windows)] mod menu;
#[cfg(windows)] mod ogg;
#[cfg(windows)] mod panel;
#[cfg(windows)] mod settings;
#[cfg(windows)] mod setup;
#[cfg(windows)] mod win;

#[cfg(not(windows))] mod linux;
#[cfg(not(windows))] use linux::{app, media, menu, panel, win};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--transcribe") {
        if let Err(e) = shared::transcribe_file(&args[1..]) { eprintln!("{e}"); std::process::exit(1) }
        return;
    }
    app::main(args);
}
